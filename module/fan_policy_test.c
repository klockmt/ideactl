// SPDX-License-Identifier: GPL-2.0-or-later
/* Runs fan_policy.h as a normal program: no kernel, no root, no fan. */
#include <stdbool.h>
#include <stdio.h>

#include "fan_policy.h"

static int failures;

#define EXPECT(condition)						\
	do {								\
		if (!(condition)) {					\
			printf("FAIL %s:%d: %s\n", __func__, __LINE__,	\
			       #condition);				\
			failures++;					\
		}							\
	} while (0)

static struct fan_policy holding(int rpm, enum heat_response response)
{
	struct fan_policy p = { .response = response };

	fan_policy_release(&p);
	fan_policy_hold(&p, rpm);
	return p;
}

static void run(struct fan_policy *p, int rounds, int celsius)
{
	struct fan_sample now = { .sensor_ok = true, .celsius = celsius, .rpm = 3000 };

	while (rounds--)
		fan_policy_step(p, &now);
}

static void accepts_only_automatic_and_the_measured_range(void)
{
	EXPECT(fan_policy_accepts(0));
	EXPECT(fan_policy_accepts(2200) && fan_policy_accepts(4500));
	EXPECT(!fan_policy_accepts(2199) && !fan_policy_accepts(4501));
	EXPECT(!fan_policy_accepts(-1) && !fan_policy_accepts(100));
}

static void holds_the_speed_while_it_is_not_hot(void)
{
	struct fan_policy p = holding(3000, HEAT_RAISES_FAN);

	run(&p, 60, 84);
	EXPECT(p.speed == 3000 && p.clock_percent == 100);
}

static void heat_raises_the_fan_to_the_maximum_and_leaves_the_clock(void)
{
	struct fan_policy p = holding(3000, HEAT_RAISES_FAN);

	run(&p, 1, 85);
	EXPECT(p.speed == 3300);
	run(&p, 60, 90);
	EXPECT(p.speed == FAN_MAX_RPM && p.clock_percent == 100);
}

static void heat_slows_the_cpu_to_the_minimum_and_leaves_the_fan(void)
{
	struct fan_policy p = holding(3000, HEAT_SLOWS_CPU);

	run(&p, 1, 85);
	EXPECT(p.clock_percent == 95);
	run(&p, 60, 90);
	EXPECT(p.clock_percent == MIN_CLOCK_PERCENT && p.speed == 3000);
}

static void cooling_down_undoes_everything(void)
{
	struct fan_policy fan = holding(3000, HEAT_RAISES_FAN);
	struct fan_policy cpu = holding(3000, HEAT_SLOWS_CPU);

	run(&fan, 60, 90);
	run(&cpu, 60, 90);
	run(&fan, 60, 82);
	run(&cpu, 60, 82);
	EXPECT(fan.speed == FAN_MAX_RPM && cpu.clock_percent == MIN_CLOCK_PERCENT);
	run(&fan, 60, 79);
	run(&cpu, 60, 79);
	EXPECT(fan.speed == 3000 && !fan.hot);
	EXPECT(cpu.clock_percent == 100 && !cpu.hot);
}

static void changing_the_answer_in_the_heat_swaps_the_two(void)
{
	struct fan_policy p = holding(3000, HEAT_SLOWS_CPU);

	run(&p, 60, 90);
	p.response = HEAT_RAISES_FAN;
	run(&p, 60, 90);
	EXPECT(p.clock_percent == 100 && p.speed == FAN_MAX_RPM);
	p.response = HEAT_SLOWS_CPU;
	run(&p, 60, 90);
	EXPECT(p.clock_percent == MIN_CLOCK_PERCENT && p.speed == 3000);
}

static void a_lower_choice_waits_for_the_heat_to_pass(void)
{
	struct fan_policy p = holding(4000, HEAT_RAISES_FAN);

	run(&p, 60, 90);
	fan_policy_hold(&p, 2200);
	EXPECT(p.speed == FAN_MAX_RPM);
	run(&p, 60, 70);
	EXPECT(p.speed == 2200);
}

static void a_hundred_degrees_means_full_speed_whatever_the_choice(void)
{
	struct fan_policy p = holding(2200, HEAT_SLOWS_CPU);

	run(&p, 1, 100);
	EXPECT(p.emergency && p.speed == FAN_MAX_RPM);
	run(&p, 60, 80);
	EXPECT(p.emergency && p.speed == FAN_MAX_RPM);
	run(&p, 60, 79);
	EXPECT(!p.emergency && p.speed == 2200);
}

static void losing_the_sensor_means_full_speed(void)
{
	struct fan_policy p = holding(2200, HEAT_SLOWS_CPU);
	struct fan_sample blind = { .sensor_ok = false };

	fan_policy_step(&p, &blind);
	fan_policy_step(&p, &blind);
	EXPECT(p.speed == 2200);
	fan_policy_step(&p, &blind);
	EXPECT(p.emergency && p.speed == FAN_MAX_RPM);
	run(&p, 60, 50);
	EXPECT(!p.emergency && p.speed == 2200);
}

static void a_fan_that_does_not_turn_means_full_speed(void)
{
	struct fan_policy p = holding(2200, HEAT_RAISES_FAN);
	struct fan_sample stopped = { .sensor_ok = true, .celsius = 50, .rpm = 0 };
	int round;

	for (round = 1; round < MAX_STOPPED_ROUNDS; round++)
		fan_policy_step(&p, &stopped);
	EXPECT(p.speed == 2200);
	fan_policy_step(&p, &stopped);
	EXPECT(p.emergency && p.speed == FAN_MAX_RPM);
}

static void release_frees_the_cpu_and_keeps_the_answer(void)
{
	struct fan_policy p = holding(3000, HEAT_SLOWS_CPU);

	run(&p, 60, 90);
	fan_policy_release(&p);
	EXPECT(p.target == 0 && p.speed == 0 && p.clock_percent == 100);
	EXPECT(p.response == HEAT_SLOWS_CPU && !p.hot && !p.emergency);
}

int main(void)
{
	accepts_only_automatic_and_the_measured_range();
	holds_the_speed_while_it_is_not_hot();
	heat_raises_the_fan_to_the_maximum_and_leaves_the_clock();
	heat_slows_the_cpu_to_the_minimum_and_leaves_the_fan();
	cooling_down_undoes_everything();
	changing_the_answer_in_the_heat_swaps_the_two();
	a_lower_choice_waits_for_the_heat_to_pass();
	a_hundred_degrees_means_full_speed_whatever_the_choice();
	losing_the_sensor_means_full_speed();
	a_fan_that_does_not_turn_means_full_speed();
	release_frees_the_cpu_and_keeps_the_answer();
	printf("fan policy: %s\n", failures ? "FAILED" : "11 tests passed");
	return failures ? 1 : 0;
}

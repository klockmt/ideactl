// SPDX-License-Identifier: GPL-2.0-or-later
/* Runs fan_policy.h as a normal program. */
#include "expect.h"
#include "fan_policy.h"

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

static void accepts_only_the_measured_range(void)
{
	EXPECT(fan_policy_accepts(1000) && fan_policy_accepts(4700));
	EXPECT(!fan_policy_accepts(999) && !fan_policy_accepts(4701));
	EXPECT(!fan_policy_accepts(-1) && !fan_policy_accepts(0));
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

/*
 * The laptop under full load with the fan at 2500 rpm, fitted to a measured run
 * (about 2 C off): the chip follows the clock at once, the heatsink in half a
 * minute. The controller's own reading of the CPU follows the chip in 12 s, and
 * with it the clock swung between 40 and 100 %, here and on the laptop.
 */
struct laptop {
	double heatsink;
	double chip;
	double controller_reading;
};

static void one_second_of_load(struct laptop *l, int clock_percent)
{
	double mhz = 4830.0 * clock_percent / 100;
	double power = mhz < 3400 ? (mhz / 3400) * (mhz / 3400) : 1;

	l->heatsink += (46 + 30 * power - l->heatsink) / 30;
	l->chip = l->heatsink + 19 * power;
	l->controller_reading += (l->chip - l->controller_reading) / 12;
}

static void slowing_the_cpu_settles_instead_of_swinging(void)
{
	struct fan_policy p = holding(2500, HEAT_SLOWS_CPU);
	struct laptop l = { .heatsink = 46, .controller_reading = 47 };
	int second, lowest = 100, highest = 0;

	for (second = 0; second < 600; second++) {
		int jitter = (second % 3 - 1) * 2;

		one_second_of_load(&l, p.clock_percent);
		run(&p, 1, (int)l.chip + jitter);
		if (second < 90)
			continue;
		lowest = fan_least(lowest, p.clock_percent);
		highest = fan_most(highest, p.clock_percent);
	}
	EXPECT(lowest >= 50 && highest <= 70 && highest - lowest <= 10);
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

static void it_says_so_until_the_reaction_is_undone(void)
{
	struct fan_policy cpu = holding(3000, HEAT_SLOWS_CPU);
	struct fan_policy fan = holding(3000, HEAT_RAISES_FAN);

	EXPECT(!fan_policy_reacting(&cpu) && !fan_policy_reacting(&fan));
	run(&cpu, 5, 90);
	run(&fan, 5, 90);
	run(&cpu, 1, 79);
	run(&fan, 1, 79);
	EXPECT(cpu.clock_percent < 100 && fan_policy_reacting(&cpu));
	EXPECT(fan.speed > 3000 && fan_policy_reacting(&fan));
	run(&cpu, 60, 79);
	run(&fan, 60, 79);
	EXPECT(!fan_policy_reacting(&cpu) && !fan_policy_reacting(&fan));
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
	EXPECT(p.emergency && p.speed == FAN_FULL_SPEED);
	run(&p, 60, 80);
	EXPECT(p.emergency && p.speed == FAN_FULL_SPEED);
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
	EXPECT(p.emergency && p.speed == FAN_FULL_SPEED);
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
	EXPECT(p.emergency && p.speed == FAN_FULL_SPEED);
}

/*
 * The controller's loop for a held speed, as read in its firmware: one step of
 * power at a time, by a reading that says 7000 rpm for a fan that barely turns.
 */
static int controller_power(int power, int speed, int real_rpm)
{
	int reading = real_rpm && real_rpm < 308 ? 7000 : real_rpm;

	if (speed == FAN_FULL_SPEED)
		return 255;
	if (reading > speed)
		return fan_most(power - 1, 0);
	return reading < speed ? fan_least(power + 1, 255) : power;
}

static void a_fan_that_barely_turns_gets_full_power(void)
{
	struct fan_policy p = holding(2200, HEAT_RAISES_FAN);
	struct fan_sample barely = { .sensor_ok = true, .celsius = 50, .rpm = 0 };
	int second, power = 40;

	for (second = 0; second < 60; second++) {
		fan_policy_step(&p, &barely);
		power = controller_power(power, p.speed, 200);
	}
	EXPECT(power == 255);
}

static void after_the_emergency_the_speed_is_a_real_one_again(void)
{
	struct fan_policy p = holding(3000, HEAT_RAISES_FAN);

	run(&p, 1, 100);
	run(&p, 1, 79);
	EXPECT(!p.emergency && p.speed <= FAN_MAX_RPM && fan_policy_accepts(p.speed));
	run(&p, 60, 79);
	EXPECT(p.speed == 3000);
}

static struct fan_policy on_curve(int celsius)
{
	struct fan_policy p = { .curve = { .levels = DEFAULT_CURVE } };
	struct fan_sample now = { .sensor_ok = true, .celsius = celsius, .board = 35 };

	fan_policy_release(&p);
	fan_policy_follow_curve(&p, &now);
	return p;
}

static void run_curve(struct fan_policy *p, int rounds, int celsius, int rpm)
{
	struct fan_sample now = { .sensor_ok = true, .celsius = celsius, .board = 35, .rpm = rpm };

	while (rounds--)
		fan_policy_step(p, &now);
}

static void a_fan_stopped_by_the_curve_is_no_fault(void)
{
	struct fan_policy p = on_curve(50);

	run_curve(&p, 600, 50, 0);
	EXPECT(p.mode == FAN_ON_CURVE && p.speed == 0);
	EXPECT(!p.emergency && !fan_policy_reacting(&p));
}

static void a_fan_that_does_not_start_again_gets_full_power(void)
{
	struct fan_policy p = on_curve(50);

	run_curve(&p, 120, 75, 0);
	EXPECT(p.emergency && p.speed == FAN_FULL_SPEED);
}

static void the_curve_reaches_full_speed_and_stops_again(void)
{
	struct fan_policy p = on_curve(50);

	run_curve(&p, 120, 84, 3000);
	EXPECT(p.speed == FAN_MAX_RPM && !fan_policy_reacting(&p));
	run_curve(&p, 200, 50, 3000);
	EXPECT(p.speed == 0);
}

static void it_never_asks_for_an_unsteady_speed(void)
{
	struct fan_policy p = on_curve(50);
	int second;

	for (second = 0; second < 2000; second++) {
		run_curve(&p, 1, second % 400 < 200 ? 88 : 48, 3000);
		EXPECT(!p.speed || fan_policy_accepts(p.speed));
	}
}

static void a_short_burst_of_heat_does_not_start_the_fan(void)
{
	struct fan_policy p = on_curve(60);

	run_curve(&p, 4, 88, 0);
	run_curve(&p, 60, 60, 0);
	EXPECT(p.speed == 0 && !fan_policy_reacting(&p));
}

static void lasting_heat_gets_full_speed_before_the_smoothed_temperature(void)
{
	struct fan_policy p = on_curve(60);

	run_curve(&p, 5, 90, 0);
	EXPECT(p.speed >= FAN_MIN_RPM && fan_policy_reacting(&p));
	run_curve(&p, 15, 90, 3000);
	EXPECT(p.speed == FAN_MAX_RPM);
}

static void a_hundred_degrees_do_not_wait_on_the_curve(void)
{
	struct fan_policy p = on_curve(60);

	run_curve(&p, 1, 100, 0);
	EXPECT(p.speed == FAN_FULL_SPEED);
}

static void release_frees_the_cpu_and_keeps_the_answer(void)
{
	struct fan_policy p = holding(3000, HEAT_SLOWS_CPU);

	run(&p, 60, 90);
	fan_policy_release(&p);
	EXPECT(p.target == 0 && p.speed == 0 && p.clock_percent == 100);
	EXPECT(p.response == HEAT_SLOWS_CPU && !p.hot && !p.emergency);
	p = on_curve(90);
	fan_policy_release(&p);
	EXPECT(p.mode == FAN_AUTOMATIC && p.curve.levels[0].rpm == 1000);
}

int main(void)
{
	accepts_only_the_measured_range();
	holds_the_speed_while_it_is_not_hot();
	heat_raises_the_fan_to_the_maximum_and_leaves_the_clock();
	heat_slows_the_cpu_to_the_minimum_and_leaves_the_fan();
	cooling_down_undoes_everything();
	slowing_the_cpu_settles_instead_of_swinging();
	changing_the_answer_in_the_heat_swaps_the_two();
	it_says_so_until_the_reaction_is_undone();
	a_lower_choice_waits_for_the_heat_to_pass();
	a_hundred_degrees_means_full_speed_whatever_the_choice();
	losing_the_sensor_means_full_speed();
	a_fan_that_does_not_turn_means_full_speed();
	a_fan_that_barely_turns_gets_full_power();
	after_the_emergency_the_speed_is_a_real_one_again();
	a_fan_stopped_by_the_curve_is_no_fault();
	a_fan_that_does_not_start_again_gets_full_power();
	the_curve_reaches_full_speed_and_stops_again();
	it_never_asks_for_an_unsteady_speed();
	a_short_burst_of_heat_does_not_start_the_fan();
	lasting_heat_gets_full_speed_before_the_smoothed_temperature();
	a_hundred_degrees_do_not_wait_on_the_curve();
	release_frees_the_cpu_and_keeps_the_answer();
	printf("fan policy: %s\n", failures ? "FAILED" : "22 tests passed");
	return failures ? 1 : 0;
}

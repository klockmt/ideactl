// SPDX-License-Identifier: GPL-2.0-or-later
/* Runs fan_curve.h as a normal program. */
#include "expect.h"
#include "fan_curve.h"

#define DEFAULT_TEXT "1000:70:54 1800:74:56 2500:77:57 3300:80:58 4000:82:60 4700:84:62"
#define COLD_BOARD 35

static struct fan_curve started(int cpu, int board)
{
	struct fan_curve c = { .levels = DEFAULT_CURVE };

	fan_curve_start(&c, cpu, board);
	return c;
}

static int after(struct fan_curve *c, int rounds, int cpu, int board)
{
	int rpm = 0;

	while (rounds--)
		rpm = fan_curve_step(c, cpu, board);
	return rpm;
}

static void the_fan_rests_until_a_level_starts(void)
{
	struct fan_curve c = started(50, COLD_BOARD);

	EXPECT(after(&c, 120, 69, COLD_BOARD) == 0);
	EXPECT(after(&c, 120, 70, COLD_BOARD) == 1000);
	EXPECT(after(&c, 120, 84, COLD_BOARD) == 4700);
}

static void either_temperature_is_enough(void)
{
	struct fan_curve c = started(45, COLD_BOARD);

	EXPECT(after(&c, 1, 45, 54) == 1000);
	EXPECT(after(&c, 1, 45, 58) == 3300);
}

/* On the laptop, starting a program took the CPU from 60 to 88 C for a few seconds. */
static void a_short_burst_does_not_start_the_fan(void)
{
	struct fan_curve c = started(60, COLD_BOARD);

	EXPECT(after(&c, 4, 88, COLD_BOARD) == 0);
	EXPECT(after(&c, 60, 60, COLD_BOARD) == 0);
	EXPECT(after(&c, 15, 88, COLD_BOARD) > 0);
}

/* Light use on the laptop: 61 C and 49 C with the fan stopped, 58 C and 48 C at 1000 rpm. */
static void it_rests_in_light_use_and_again_after_a_load(void)
{
	struct fan_curve c = started(61, 49);

	EXPECT(after(&c, 600, 61, 49) == 0);
	EXPECT(after(&c, 120, 90, 57) == 4700);
	EXPECT(after(&c, 180, 58, 48) == 0);
}

static void it_goes_down_one_level_at_a_time_and_slowly(void)
{
	struct fan_curve c = started(84, COLD_BOARD);

	EXPECT(c.level == CURVE_LEVELS);
	after(&c, 3 * CALM_ROUNDS, 45, COLD_BOARD);
	EXPECT(c.level >= CURVE_LEVELS - 3 && c.level < CURVE_LEVELS);
	EXPECT(after(&c, 6 * CALM_ROUNDS, 45, COLD_BOARD) == 0);
}

static void it_stays_until_well_below_where_it_started(void)
{
	struct fan_curve c = started(70, COLD_BOARD);

	EXPECT(after(&c, 300, 61, COLD_BOARD) == 1000);
	EXPECT(after(&c, 60, 57, COLD_BOARD) == 0);
	c = started(50, 54);
	EXPECT(after(&c, 300, 50, 51) == 1000);
	EXPECT(after(&c, 60, 50, 49) == 0);
}

static void it_starts_at_the_right_level(void)
{
	struct fan_curve c = started(81, COLD_BOARD);

	EXPECT(c.level == 4);
}

static void reads_a_table(void)
{
	struct fan_level levels[CURVE_LEVELS];

	EXPECT(fan_curve_parse(DEFAULT_TEXT, levels));
	EXPECT(levels[0].rpm == 1000 && levels[5].cpu == 84 && levels[5].board == 62);
	EXPECT(fan_curve_parse(DEFAULT_TEXT "\n", levels));
}

static void refuses_a_bad_table(void)
{
	static const char * const bad[] = {
		"", "1000:65:46", DEFAULT_TEXT " 4700:84:56", DEFAULT_TEXT "x",
		"0:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56",
		"900:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56",
		"1050:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56",
		"1000:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4800:84:56",
		"1000:65:46 1800:64:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56",
		"1000:65:46 1800:70:45 2500:74:50 3300:78:52 4000:81:54 4700:84:56",
		"2000:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56",
		"1000:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:86:56",
		"1000:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:99",
		"-1000:65:46 1800:70:48 2500:74:50 3300:78:52 4000:81:54 4700:84:56",
	};
	struct fan_level levels[CURVE_LEVELS];
	unsigned int i;

	for (i = 0; i < sizeof(bad) / sizeof(bad[0]); i++) {
		if (fan_curve_parse(bad[i], levels))
			printf("accepted \"%s\"\n", bad[i]);
		EXPECT(!fan_curve_parse(bad[i], levels));
	}
}

int main(void)
{
	the_fan_rests_until_a_level_starts();
	either_temperature_is_enough();
	a_short_burst_does_not_start_the_fan();
	it_rests_in_light_use_and_again_after_a_load();
	it_goes_down_one_level_at_a_time_and_slowly();
	it_stays_until_well_below_where_it_started();
	it_starts_at_the_right_level();
	reads_a_table();
	refuses_a_bad_table();
	printf("fan curve: %s\n", failures ? "FAILED" : "9 tests passed");
	return failures ? 1 : 0;
}

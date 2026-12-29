/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * The user's own automatic mode: a table from temperature to fan speed.
 *
 * Modeled on the controller's own tables, where each level starts at a
 * temperature of the board and ends some degrees below it. Those tables mostly
 * ignore the CPU, so here every level has a temperature for it too, and the
 * sensor that asks for more wins. No hardware here, as in fan_policy.h.
 */
#ifndef FAN_CURVE_H
#define FAN_CURVE_H

/*
 * Measured on the laptop: steady down to 800 rpm, uneven at 700, and at 600 the
 * reading already fails now and then. Full power gives 4700.
 */
#define FAN_MIN_RPM		1000
#define FAN_MAX_RPM		4700
/*
 * Not a speed: all the power, whatever the tachometer says. The controller reads
 * a fan that barely turns as 7000 rpm, so asking it for 4700 would cut the power.
 */
#define FAN_FULL_SPEED		10000

#define HOT_CELSIUS		85

#define CURVE_LEVELS		6

/* A level ends this far below where it starts. The fan stops later still, so it rests longer. */
#define CPU_HYSTERESIS		5
#define BOARD_HYSTERESIS	4
#define STOP_EXTRA		5

/* How slowly the smoothed temperature follows, in rounds, about the same as the controller's. */
#define SMOOTHING_ROUNDS	12

/* Rounds below the end of a level before leaving it, one level at a time. */
#define CALM_ROUNDS		10

struct fan_level {
	int rpm;
	int cpu;	/* starts at either temperature, in Celsius */
	int board;
};

struct fan_curve {
	struct fan_level levels[CURVE_LEVELS];
	int level;		/* 0 is a stopped fan, otherwise levels[level - 1] */
	int cpu_hundredths;	/* smoothed, so that a short burst does not start the fan */
	int calm_rounds;
};

/*
 * Tuned on the laptop: in light use the CPU stays near 60 C and the board below
 * 50 C, also with the fan stopped. The first speed is not the slowest one: 1000 rpm
 * cooled the CPU by 3 C only, so the fan ran on without getting to stop again.
 */
#define DEFAULT_CURVE {				\
	{ .rpm = 1800, .cpu = 70, .board = 54 },	\
	{ .rpm = 2200, .cpu = 74, .board = 56 },	\
	{ .rpm = 2700, .cpu = 77, .board = 57 },	\
	{ .rpm = 3300, .cpu = 80, .board = 58 },	\
	{ .rpm = 4000, .cpu = 82, .board = 60 },	\
	{ .rpm = 4700, .cpu = 84, .board = 62 },	\
}

static inline bool fan_level_accepts(const struct fan_level *l)
{
	return l->rpm >= FAN_MIN_RPM && l->rpm <= FAN_MAX_RPM && l->rpm % 100 == 0 &&
	       l->cpu >= 40 && l->cpu <= HOT_CELSIUS && l->board >= 30 && l->board <= 70;
}

static inline bool fan_curve_accepts(const struct fan_level *levels)
{
	int i;

	for (i = 0; i < CURVE_LEVELS; i++) {
		if (!fan_level_accepts(&levels[i]))
			return false;
		if (i && (levels[i].rpm < levels[i - 1].rpm || levels[i].cpu < levels[i - 1].cpu ||
			  levels[i].board < levels[i - 1].board))
			return false;
	}
	return true;
}

/* Reads "rpm:cpu:board" once per level, separated by spaces. */
static inline bool fan_curve_parse(const char *text, struct fan_level *levels)
{
	int i, used;

	for (i = 0; i < CURVE_LEVELS; i++) {
		used = 0;
		if (sscanf(text, "%d:%d:%d%n", &levels[i].rpm, &levels[i].cpu,
			   &levels[i].board, &used) != 3 || !used)
			return false;
		text += used;
	}
	return (*text == '\0' || *text == '\n') && fan_curve_accepts(levels);
}

static inline void fan_curve_climb(struct fan_curve *c, int cpu, int board)
{
	while (c->level < CURVE_LEVELS &&
	       (cpu >= c->levels[c->level].cpu || board >= c->levels[c->level].board)) {
		c->level++;
		c->calm_rounds = 0;
	}
}

static inline void fan_curve_descend(struct fan_curve *c, int cpu, int board)
{
	const struct fan_level *now = &c->levels[c->level - 1];
	int cpu_end = now->cpu - CPU_HYSTERESIS - (c->level == 1 ? STOP_EXTRA : 0);

	if (cpu >= cpu_end || board >= now->board - BOARD_HYSTERESIS) {
		c->calm_rounds = 0;
	} else if (++c->calm_rounds >= CALM_ROUNDS) {
		c->level--;
		c->calm_rounds = 0;
	}
}

/* One round, once a second. Returns the speed in rpm, 0 for a stopped fan. */
static inline int fan_curve_step(struct fan_curve *c, int cpu, int board)
{
	c->cpu_hundredths += (cpu * 100 - c->cpu_hundredths) / SMOOTHING_ROUNDS;
	cpu = (c->cpu_hundredths + 50) / 100;
	fan_curve_climb(c, cpu, board);
	if (c->level)
		fan_curve_descend(c, cpu, board);
	return c->level ? c->levels[c->level - 1].rpm : 0;
}

/* Starts at the right level at once, whatever happened before. */
static inline int fan_curve_start(struct fan_curve *c, int cpu, int board)
{
	c->level = 0;
	c->calm_rounds = 0;
	c->cpu_hundredths = cpu * 100;
	return fan_curve_step(c, cpu, board);
}

#endif

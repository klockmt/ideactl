/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * What to do with the fan and the CPU clock while the user holds a speed or runs
 * their own automatic mode (fan_curve.h).
 *
 * No hardware here: the module calls fan_policy_step() once a second with what
 * it read and applies `speed` and `clock_percent`. fan_policy_test.c runs the
 * same code as a normal program.
 */
#ifndef FAN_POLICY_H
#define FAN_POLICY_H

#include "fan_curve.h"

#define COOL_CELSIUS		80	/* below it, undo what the heat caused */
#define EMERGENCY_CELSIUS	100

/*
 * Rounds of heat before the answer on the user's curve. Starting a program heats
 * the CPU for a few seconds, and that alone should not wake a stopped fan.
 */
#define CURVE_HOT_ROUNDS	5

#define RAISE_RPM		300
#define LOWER_RPM		100
#define CLOCK_STEP_PERCENT	5
#define MIN_CLOCK_PERCENT	30

/* Rounds without a temperature, or without the fan turning, before the emergency. */
#define MAX_BLIND_ROUNDS	3
#define MAX_STOPPED_ROUNDS	10	/* starting from 0 rpm takes some seconds */
#define TURNING_RPM		300

enum fan_mode {
	FAN_AUTOMATIC,		/* Lenovo's, nothing here runs */
	FAN_HELD,
	FAN_ON_CURVE,
};

enum heat_response {
	HEAT_RAISES_FAN,
	HEAT_SLOWS_CPU,
};

struct fan_sample {
	bool sensor_ok;
	int celsius;
	int board;
	int rpm;
};

struct fan_policy {
	enum heat_response response;
	enum fan_mode mode;
	struct fan_curve curve;
	int target;		/* what the user or the curve wants in rpm, 0 is a stopped fan */
	int speed;		/* what to ask from the fan: rpm, 0 or FAN_FULL_SPEED */
	int clock_percent;	/* of the CPU's highest clock */
	bool hot;
	bool raised;		/* the fan is above the target because of heat */
	bool emergency;
	int hot_rounds;
	int blind_rounds;
	int stopped_rounds;
};

static inline int fan_least(int a, int b)
{
	return a < b ? a : b;
}

static inline int fan_most(int a, int b)
{
	return a > b ? a : b;
}

static inline bool fan_policy_accepts(long rpm)
{
	return rpm >= FAN_MIN_RPM && rpm <= FAN_MAX_RPM;
}

/* What the user is told: it lasts until the fan and the clock are back, not only while hot. */
static inline bool fan_policy_reacting(const struct fan_policy *p)
{
	return p->hot || p->raised || p->clock_percent < 100;
}

/* Back to automatic, with the CPU free. Keeps the user's choices for the next time. */
static inline void fan_policy_release(struct fan_policy *p)
{
	*p = (struct fan_policy){
		.response = p->response,
		.curve = p->curve,
		.clock_percent = 100,
	};
}

/* While it is hot, a lower choice waits until it cools down. */
static inline void fan_policy_choose(struct fan_policy *p, enum fan_mode mode, int rpm)
{
	p->mode = mode;
	p->target = rpm;
	if (p->hot || p->emergency)
		p->speed = fan_most(p->speed, rpm);
	else
		p->speed = rpm;
}

static inline void fan_policy_hold(struct fan_policy *p, int rpm)
{
	fan_policy_choose(p, FAN_HELD, rpm);
}

static inline void fan_policy_follow_curve(struct fan_policy *p, const struct fan_sample *now)
{
	fan_policy_choose(p, FAN_ON_CURVE, fan_curve_start(&p->curve, now->celsius, now->board));
}

static inline void fan_policy_watch_faults(struct fan_policy *p, const struct fan_sample *now)
{
	p->blind_rounds = now->sensor_ok ? 0 : p->blind_rounds + 1;
	if (now->sensor_ok)
		p->stopped_rounds = !p->speed || now->rpm >= TURNING_RPM ? 0 :
				    p->stopped_rounds + 1;

	if (p->blind_rounds >= MAX_BLIND_ROUNDS || p->stopped_rounds >= MAX_STOPPED_ROUNDS)
		p->emergency = true;
	else if (now->sensor_ok && now->celsius >= EMERGENCY_CELSIUS)
		p->emergency = true;
	else if (now->sensor_ok && now->celsius < COOL_CELSIUS && !p->stopped_rounds)
		p->emergency = false;
}

static inline void fan_policy_watch_heat(struct fan_policy *p, int celsius)
{
	int patience = p->mode == FAN_ON_CURVE ? CURVE_HOT_ROUNDS : 1;

	p->hot_rounds = celsius >= HOT_CELSIUS ? p->hot_rounds + 1 : 0;
	p->hot = p->hot_rounds >= patience || (p->hot && celsius >= COOL_CELSIUS);
}

/* Never stops between a stopped fan and its slowest steady speed. */
static inline int fan_lower_speed(const struct fan_policy *p)
{
	int speed = p->speed - LOWER_RPM;

	return speed < FAN_MIN_RPM ? p->target : fan_most(speed, p->target);
}

/* The one not chosen always goes back, so changing the answer in the heat works. */
static inline void fan_policy_react(struct fan_policy *p, int celsius)
{
	bool raise = p->response == HEAT_RAISES_FAN;
	bool too_hot = p->hot && celsius >= HOT_CELSIUS;
	bool cool = !p->hot;

	if (too_hot && raise)
		p->speed = fan_least(fan_most(p->speed + RAISE_RPM, FAN_MIN_RPM), FAN_MAX_RPM);
	else if (cool || !raise)
		p->speed = fan_lower_speed(p);

	if (too_hot && !raise)
		p->clock_percent = fan_most(p->clock_percent - CLOCK_STEP_PERCENT,
					    MIN_CLOCK_PERCENT);
	else if (cool || raise)
		p->clock_percent = fan_least(p->clock_percent + CLOCK_STEP_PERCENT, 100);

	/* Below the target is the curve asking for more; it gets it at once, hot or not. */
	p->speed = fan_most(p->speed, p->target);
	p->raised = p->speed > p->target && (p->raised || (raise && too_hot));
}

/* One round, once a second, not under Lenovo's automatic control. */
static inline void fan_policy_step(struct fan_policy *p, const struct fan_sample *now)
{
	fan_policy_watch_faults(p, now);
	if (now->sensor_ok)
		fan_policy_watch_heat(p, now->celsius);

	if (p->emergency) {
		p->speed = FAN_FULL_SPEED;
		p->raised = true;
		return;
	}
	p->speed = fan_least(p->speed, FAN_MAX_RPM);
	if (!now->sensor_ok)
		return;
	if (p->mode == FAN_ON_CURVE)
		p->target = fan_curve_step(&p->curve, now->celsius, now->board);
	fan_policy_react(p, now->celsius);
}

#endif

/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * What to do with the fan and the CPU clock while the user holds a speed.
 *
 * No hardware here: the module calls fan_policy_step() once a second with what
 * it read and applies `speed` and `clock_percent`. fan_policy_test.c runs the
 * same code as a normal program.
 */
#ifndef FAN_POLICY_H
#define FAN_POLICY_H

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
#define COOL_CELSIUS		80	/* below it, undo what the heat caused */
#define EMERGENCY_CELSIUS	100

#define RAISE_RPM		300
#define LOWER_RPM		100
#define CLOCK_STEP_PERCENT	5
#define MIN_CLOCK_PERCENT	30

/* Rounds without a temperature, or without the fan turning, before the emergency. */
#define MAX_BLIND_ROUNDS	3
#define MAX_STOPPED_ROUNDS	10	/* starting from 0 rpm takes some seconds */
#define TURNING_RPM		300

enum heat_response {
	HEAT_RAISES_FAN,
	HEAT_SLOWS_CPU,
};

struct fan_sample {
	bool sensor_ok;
	int celsius;
	int rpm;
};

struct fan_policy {
	enum heat_response response;
	int target;		/* what the user chose in rpm, 0 is automatic */
	int speed;		/* what to ask from the fan: rpm, 0 or FAN_FULL_SPEED */
	int clock_percent;	/* of the CPU's highest clock */
	bool hot;
	bool emergency;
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
	return rpm == 0 || (rpm >= FAN_MIN_RPM && rpm <= FAN_MAX_RPM);
}

/* What the user is told: it lasts until the fan and the clock are back, not only while hot. */
static inline bool fan_policy_reacting(const struct fan_policy *p)
{
	return p->hot || p->speed != p->target || p->clock_percent < 100;
}

/* Back to automatic, with the CPU free. Keeps the answer to heat for the next time. */
static inline void fan_policy_release(struct fan_policy *p)
{
	enum heat_response response = p->response;

	*p = (struct fan_policy){ .response = response, .clock_percent = 100 };
}

/* Holds a new speed. While it is hot, a lower choice waits until it cools down. */
static inline void fan_policy_hold(struct fan_policy *p, int rpm)
{
	p->target = rpm;
	if (p->hot || p->emergency)
		p->speed = fan_most(p->speed, rpm);
	else
		p->speed = rpm;
}

static inline void fan_policy_watch_faults(struct fan_policy *p, const struct fan_sample *now)
{
	p->blind_rounds = now->sensor_ok ? 0 : p->blind_rounds + 1;
	if (now->sensor_ok)
		p->stopped_rounds = now->rpm >= TURNING_RPM ? 0 : p->stopped_rounds + 1;

	if (p->blind_rounds >= MAX_BLIND_ROUNDS || p->stopped_rounds >= MAX_STOPPED_ROUNDS)
		p->emergency = true;
	else if (now->sensor_ok && now->celsius >= EMERGENCY_CELSIUS)
		p->emergency = true;
	else if (now->sensor_ok && now->celsius < COOL_CELSIUS && !p->stopped_rounds)
		p->emergency = false;
}

/* The one not chosen always goes back, so changing the answer in the heat works. */
static inline void fan_policy_react(struct fan_policy *p, int celsius)
{
	bool raise = p->response == HEAT_RAISES_FAN;

	if (celsius >= HOT_CELSIUS && raise)
		p->speed = fan_least(p->speed + RAISE_RPM, FAN_MAX_RPM);
	else if (celsius < COOL_CELSIUS || !raise)
		p->speed = fan_most(p->speed - LOWER_RPM, p->target);

	if (celsius >= HOT_CELSIUS && !raise)
		p->clock_percent = fan_most(p->clock_percent - CLOCK_STEP_PERCENT,
					    MIN_CLOCK_PERCENT);
	else if (celsius < COOL_CELSIUS || raise)
		p->clock_percent = fan_least(p->clock_percent + CLOCK_STEP_PERCENT, 100);
}

/* One round, once a second, only while a speed is held. */
static inline void fan_policy_step(struct fan_policy *p, const struct fan_sample *now)
{
	fan_policy_watch_faults(p, now);
	if (now->sensor_ok)
		p->hot = now->celsius >= HOT_CELSIUS ||
			 (p->hot && now->celsius >= COOL_CELSIUS);

	if (p->emergency) {
		p->speed = FAN_FULL_SPEED;
		return;
	}
	p->speed = fan_least(p->speed, FAN_MAX_RPM);
	if (now->sensor_ok)
		fan_policy_react(p, now->celsius);
}

#endif

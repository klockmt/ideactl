// SPDX-License-Identifier: GPL-2.0-or-later
/* Talks to the embedded controller, and reads the CPU's own temperature. */
#include <linux/acpi.h>
#include <linux/bits.h>
#include <linux/bug.h>
#include <linux/delay.h>

#include <asm/amd/node.h>

#include "controller.h"

/* Offsets in the controller's memory, named as in the DSDT. */
#define EC_RAM_FANS	0x06	/* speed in hundreds of rpm */
#define EC_RAM_CPUS	0xb1	/* temperatures of the board in Celsius: the one its own */
#define EC_RAM_CHIS	0xb7	/* tables follow, and one they use only to start the fan */
/* What FANS holds for any speed below 308 rpm. */
#define FANS_NEARLY_STOPPED	70

/*
 * Commands read in the firmware, version 1.26. A speed of 0 stops the fan, it is
 * not automatic.
 */
#define EC_CMD_FAN	0x46
#define EC_FAN_AUTOMATIC	0x84
#define EC_CMD_MODE	0x59
#define EC_MODE_FULL_SPEED	0x77	/* ignores the tachometer, until EC_MODE_NORMAL */
#define EC_MODE_NORMAL	0x76

/* The CPU's own temperature register, read as k10temp does. */
#define SMN_CPU_TEMPERATURE	0x00059800
#define TEMPERATURE_SHIFT	21	/* in steps of 1/8 C */
#define TEMPERATURE_RANGE_SEL	BIT(19)
#define TEMPERATURE_TJ_SEL	GENMASK(17, 16)
#define TEMPERATURE_OFFSET	49	/* with either selection, the scale starts at -49 C */

#define GIVE_BACK_TRIES	3

/* The callers hold the lock of the fan. */
static bool at_full_speed;

static int send(u8 command, u8 value)
{
	return ec_transaction(command, &value, 1, NULL, 0);
}

int controller_read_rpm(int *rpm)
{
	u8 hundreds;
	int err = ec_read(EC_RAM_FANS, &hundreds);

	if (!err)
		*rpm = hundreds == FANS_NEARLY_STOPPED ? 0 : hundreds * 100;
	return err;
}

/*
 * Not the controller's own reading of the CPU (CPUT): it is smoothed, and was up
 * to 15 C behind while the CPU heated.
 */
static int read_cpu_celsius(int *celsius)
{
	u32 value;
	int err = amd_smn_read(0, SMN_CPU_TEMPERATURE, &value);

	if (err)
		return err;
	*celsius = value >> TEMPERATURE_SHIFT >> 3;
	if ((value & TEMPERATURE_RANGE_SEL) || (value & TEMPERATURE_TJ_SEL) == TEMPERATURE_TJ_SEL)
		*celsius -= TEMPERATURE_OFFSET;
	return 0;
}

int controller_read_board(int sensor, int *celsius)
{
	u8 value;
	int err = ec_read(sensor ? EC_RAM_CHIS : EC_RAM_CPUS, &value);

	if (err)
		return err;
	*celsius = value;
	return value && value < 128 ? 0 : -EIO;
}

struct fan_sample controller_sample(void)
{
	struct fan_sample now = {};

	if (controller_read_rpm(&now.rpm) || read_cpu_celsius(&now.celsius) ||
	    controller_read_board(0, &now.board))
		return now;
	now.sensor_ok = now.celsius > 0 && now.celsius < 128;
	return now;
}

/* The policy asks only for steady speeds, or for 0 on the user's curve. Checked again here. */
int controller_set_speed(int speed)
{
	int err = 0;

	if (speed == FAN_FULL_SPEED) {
		err = send(EC_CMD_MODE, EC_MODE_FULL_SPEED);
		at_full_speed = at_full_speed || !err;
		return err;
	}
	if (WARN_ON_ONCE(speed && !fan_policy_accepts(speed)))
		return -EINVAL;
	if (at_full_speed)
		err = send(EC_CMD_MODE, EC_MODE_NORMAL);
	if (err)
		return err;
	at_full_speed = false;
	return send(EC_CMD_FAN, speed / 100);
}

int controller_give_back(void)
{
	int try, err;

	for (try = 0; try < GIVE_BACK_TRIES; try++) {
		/* The first leaves a held speed, the second leaves full speed. */
		err = send(EC_CMD_FAN, EC_FAN_AUTOMATIC) ?: send(EC_CMD_MODE, EC_MODE_NORMAL);
		if (!err) {
			at_full_speed = false;
			return 0;
		}
		msleep(100);
	}
	return err;
}

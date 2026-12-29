/* SPDX-License-Identifier: GPL-2.0-or-later */
#ifndef CONTROLLER_H
#define CONTROLLER_H

#include <linux/types.h>

#include "fan_policy.h"

int controller_read_rpm(int *rpm);
struct fan_sample controller_sample(void);
/* Takes FAN_FULL_SPEED too. The controller then holds it, whatever the temperature. */
int controller_set_speed(int speed);
/* Back to Lenovo's automatic control. */
int controller_give_back(void);

#endif

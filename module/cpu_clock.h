/* SPDX-License-Identifier: GPL-2.0-or-later */
#ifndef CPU_CLOCK_H
#define CPU_CLOCK_H

int cpu_clock_start(void);
void cpu_clock_stop(void);
/* Of the highest clock; 100 takes the limit away. */
void cpu_clock_set_percent(int percent);

#endif

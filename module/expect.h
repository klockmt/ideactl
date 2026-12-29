/* SPDX-License-Identifier: GPL-2.0-or-later */
/* For the *_test.c files, which run as normal programs: no kernel, no root, no fan. */
#ifndef EXPECT_H
#define EXPECT_H

#include <stdbool.h>
#include <stdio.h>

static int failures;

#define EXPECT(condition)						\
	do {								\
		if (!(condition)) {					\
			printf("FAIL %s:%d: %s\n", __func__, __LINE__,	\
			       #condition);				\
			failures++;					\
		}							\
	} while (0)

#endif

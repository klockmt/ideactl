// SPDX-License-Identifier: GPL-2.0-or-later
/*
 * Fan speed of the Lenovo IdeaPad Slim 3 15ARP10, through its embedded controller.
 *
 * The controller holds the speed it is asked for and then stops looking at the
 * temperature, and nothing makes it leave that state by itself. So this module
 * reads the temperature every second while a speed is held, reacts to heat
 * (fan_policy.h) and gives the fan back on suspend, shutdown and unload.
 *
 * Files, in the hwmon directory named "ideapad_ec_fan":
 *   fan1_input     speed in rpm
 *   fan1_target    speed to hold in rpm, 0 is automatic
 *   heat_response  "fan" raises the fan when it gets hot, "cpu" slows the CPU
 *   heat_state     "normal", "hot" while it reacts to heat, or "emergency"
 */
#define pr_fmt(fmt) KBUILD_MODNAME ": " fmt

#include <linux/acpi.h>
#include <linux/cpu.h>
#include <linux/cpufreq.h>
#include <linux/delay.h>
#include <linux/dmi.h>
#include <linux/hwmon.h>
#include <linux/hwmon-sysfs.h>
#include <linux/module.h>
#include <linux/mutex.h>
#include <linux/platform_device.h>
#include <linux/pm_qos.h>
#include <linux/workqueue.h>

#include <asm/amd/node.h>

#include "fan_policy.h"

/* Offset in the controller's memory, named as in the DSDT. */
#define EC_RAM_FANS	0x06	/* speed in hundreds of rpm */
/* What FANS holds for any speed below 308 rpm. */
#define FANS_NEARLY_STOPPED	70

/*
 * Commands read in the firmware, version 1.26. A speed of 0 would stop the fan,
 * it is not automatic: only send_speed() and give_back() may use EC_CMD_FAN.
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

#define ROUND_DELAY	HZ
#define GIVE_BACK_TRIES	3

struct ideapad_fan {
	struct mutex lock;		/* everything below, and the commands */
	struct fan_policy policy;
	int sent;			/* the last policy.speed the controller took */
	bool closed;			/* going away: take no new speed */
	struct delayed_work round;
	struct device *hwmon;
};

static struct ideapad_fan fan;

/* ---- CPU clock ---- */

/* Requests belong to a cpufreq policy, which may come and go: see on_cpufreq_policy(). */
static DEFINE_PER_CPU(struct freq_qos_request, clock_limit);
static DEFINE_MUTEX(clock_lock);
static int clock_percent = 100;

static s32 clock_for(struct cpufreq_policy *policy, int percent)
{
	if (percent >= 100)
		return FREQ_QOS_MAX_DEFAULT_VALUE;
	return policy->cpuinfo.max_freq / 100 * percent;
}

static void add_clock_limit(struct cpufreq_policy *policy)
{
	struct freq_qos_request *limit = &per_cpu(clock_limit, policy->cpu);
	int err;

	guard(mutex)(&clock_lock);
	if (freq_qos_request_active(limit))
		return;
	err = freq_qos_add_request(&policy->constraints, limit, FREQ_QOS_MAX,
				   clock_for(policy, clock_percent));
	if (err < 0)
		pr_warn("cannot limit the clock of CPU %u: %d\n", policy->cpu, err);
}

static void remove_clock_limit(unsigned int cpu)
{
	struct freq_qos_request *limit = &per_cpu(clock_limit, cpu);

	guard(mutex)(&clock_lock);
	if (freq_qos_request_active(limit))
		freq_qos_remove_request(limit);
}

static int on_cpufreq_policy(struct notifier_block *block, unsigned long event, void *data)
{
	struct cpufreq_policy *policy = data;

	if (event == CPUFREQ_CREATE_POLICY)
		add_clock_limit(policy);
	else if (event == CPUFREQ_REMOVE_POLICY)
		remove_clock_limit(policy->cpu);
	return NOTIFY_OK;
}

static struct notifier_block cpufreq_policy_block = {
	.notifier_call = on_cpufreq_policy,
};

static void set_clock_percent(int percent)
{
	unsigned int cpu;

	guard(mutex)(&clock_lock);
	if (percent == clock_percent)
		return;
	clock_percent = percent;
	for_each_possible_cpu(cpu) {
		struct freq_qos_request *limit = &per_cpu(clock_limit, cpu);
		struct cpufreq_policy *policy = cpufreq_cpu_get(cpu);

		if (!policy)
			continue;
		if (policy->cpu == cpu && freq_qos_request_active(limit))
			freq_qos_update_request(limit, clock_for(policy, percent));
		cpufreq_cpu_put(policy);
	}
}

static int start_clock_limits(void)
{
	unsigned int cpu;
	int err = cpufreq_register_notifier(&cpufreq_policy_block, CPUFREQ_POLICY_NOTIFIER);

	if (err)
		return err;
	for_each_possible_cpu(cpu) {
		struct cpufreq_policy *policy = cpufreq_cpu_get(cpu);

		if (!policy)
			continue;
		if (policy->cpu == cpu)
			add_clock_limit(policy);
		cpufreq_cpu_put(policy);
	}
	return 0;
}

static void stop_clock_limits(void)
{
	unsigned int cpu;

	cpufreq_unregister_notifier(&cpufreq_policy_block, CPUFREQ_POLICY_NOTIFIER);
	for_each_possible_cpu(cpu)
		remove_clock_limit(cpu);
}

/* ---- Embedded controller ---- */

static int send(u8 command, u8 value)
{
	return ec_transaction(command, &value, 1, NULL, 0);
}

static int read_rpm(int *rpm)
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

static struct fan_sample take_sample(void)
{
	struct fan_sample now = {};

	if (read_rpm(&now.rpm) || read_cpu_celsius(&now.celsius))
		return now;
	now.sensor_ok = now.celsius > 0 && now.celsius < 128;
	return now;
}

/* The policy never asks for less than FAN_MIN_RPM; checked again because 0 stops the fan. */
static int send_speed(int rpm)
{
	if (rpm == FAN_FULL_SPEED)
		return send(EC_CMD_MODE, EC_MODE_FULL_SPEED);
	if (WARN_ON_ONCE(!rpm || !fan_policy_accepts(rpm)))
		return -EINVAL;
	return send(EC_CMD_FAN, rpm / 100);
}

/* Returns the fan to the automatic control and frees the CPU clock. */
static int give_back(void)
{
	int try, err;

	lockdep_assert_held(&fan.lock);
	for (try = 0; try < GIVE_BACK_TRIES; try++) {
		/* The first leaves a held speed, the second leaves full speed. */
		err = send(EC_CMD_FAN, EC_FAN_AUTOMATIC) ?: send(EC_CMD_MODE, EC_MODE_NORMAL);
		if (!err)
			break;
		msleep(100);
	}
	if (err) {
		pr_err("the fan did not go back to automatic: %d\n", err);
		return err;
	}
	fan.sent = 0;
	fan_policy_release(&fan.policy);
	set_clock_percent(100);
	return 0;
}

static int apply_policy(void)
{
	int err = 0;

	lockdep_assert_held(&fan.lock);
	set_clock_percent(fan.policy.clock_percent);
	if (fan.policy.speed == fan.sent)
		return 0;
	if (fan.sent == FAN_FULL_SPEED)
		err = send(EC_CMD_MODE, EC_MODE_NORMAL);
	if (!err)
		err = send_speed(fan.policy.speed);
	if (!err)
		fan.sent = fan.policy.speed;
	return err;
}

/* A command that failed is sent again in the next round, because `sent` did not change. */
static void one_round(struct work_struct *work)
{
	bool was_emergency;
	struct fan_sample now;
	int err;

	guard(mutex)(&fan.lock);
	if (!fan.policy.target || fan.closed)
		return;
	was_emergency = fan.policy.emergency;
	now = take_sample();
	fan_policy_step(&fan.policy, &now);
	if (fan.policy.emergency && !was_emergency)
		pr_warn("full speed: %d C, %d rpm, sensor %s\n", now.celsius, now.rpm,
			now.sensor_ok ? "ok" : "lost");
	err = apply_policy();
	if (err)
		pr_warn_ratelimited("the controller refused a speed: %d\n", err);
	schedule_delayed_work(&fan.round, ROUND_DELAY);
}

/* ---- What the user can ask ---- */

static int hold_speed(int rpm)
{
	int err;

	guard(mutex)(&fan.lock);
	if (fan.closed)
		return -ESHUTDOWN;
	if (!rpm)
		return give_back();
	if (!take_sample().sensor_ok)
		return -EIO;
	fan_policy_hold(&fan.policy, rpm);
	err = apply_policy();
	if (err) {
		give_back();
		return err;
	}
	schedule_delayed_work(&fan.round, ROUND_DELAY);
	return 0;
}

static umode_t fan_is_visible(const void *data, enum hwmon_sensor_types type, u32 attr,
			      int channel)
{
	return attr == hwmon_fan_target ? 0644 : 0444;
}

static int fan_read(struct device *dev, enum hwmon_sensor_types type, u32 attr, int channel,
		    long *value)
{
	int rpm, err;

	switch (attr) {
	case hwmon_fan_input:
		err = read_rpm(&rpm);
		if (!err)
			*value = rpm;
		return err;
	case hwmon_fan_target:
		scoped_guard(mutex, &fan.lock)
			*value = fan.policy.target;
		return 0;
	case hwmon_fan_min:
		*value = FAN_MIN_RPM;
		return 0;
	case hwmon_fan_max:
		*value = FAN_MAX_RPM;
		return 0;
	default:
		return -EOPNOTSUPP;
	}
}

static int fan_write(struct device *dev, enum hwmon_sensor_types type, u32 attr, int channel,
		     long value)
{
	if (attr != hwmon_fan_target)
		return -EOPNOTSUPP;
	if (!fan_policy_accepts(value) || value % 100)
		return -EINVAL;
	return hold_speed(value);
}

static const char * const heat_responses[] = {
	[HEAT_RAISES_FAN] = "fan",
	[HEAT_SLOWS_CPU] = "cpu",
};

static ssize_t heat_response_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	guard(mutex)(&fan.lock);
	return sysfs_emit(buf, "%s\n", heat_responses[fan.policy.response]);
}

static ssize_t heat_response_store(struct device *dev, struct device_attribute *attr,
				   const char *buf, size_t count)
{
	int response = sysfs_match_string(heat_responses, buf);

	if (response < 0)
		return response;
	guard(mutex)(&fan.lock);
	fan.policy.response = response;
	return count;
}
static DEVICE_ATTR_RW(heat_response);

static ssize_t heat_state_show(struct device *dev, struct device_attribute *attr, char *buf)
{
	guard(mutex)(&fan.lock);
	if (fan.policy.emergency)
		return sysfs_emit(buf, "emergency\n");
	return sysfs_emit(buf, "%s\n", fan_policy_reacting(&fan.policy) ? "hot" : "normal");
}
static DEVICE_ATTR_RO(heat_state);

static struct attribute *heat_attrs[] = {
	&dev_attr_heat_response.attr,
	&dev_attr_heat_state.attr,
	NULL
};
ATTRIBUTE_GROUPS(heat);

static const struct hwmon_ops fan_ops = {
	.is_visible = fan_is_visible,
	.read = fan_read,
	.write = fan_write,
};

static const struct hwmon_channel_info * const fan_channels[] = {
	HWMON_CHANNEL_INFO(fan, HWMON_F_INPUT | HWMON_F_TARGET | HWMON_F_MIN | HWMON_F_MAX),
	NULL
};

static const struct hwmon_chip_info fan_chip = {
	.ops = &fan_ops,
	.info = fan_channels,
};

/* ---- Life of the module ---- */

/* With the fan given back, a round still on its way finds nothing to hold and ends. */
static void let_go(bool for_good)
{
	scoped_guard(mutex, &fan.lock) {
		fan.closed = for_good;
		give_back();
	}
	cancel_delayed_work_sync(&fan.round);
}

static int fan_probe(struct platform_device *pdev)
{
	int err;

	/* A speed may be left from before a reboot. */
	scoped_guard(mutex, &fan.lock) {
		fan.closed = false;
		err = give_back();
	}
	if (err)
		return err;
	err = start_clock_limits();
	if (err)
		return err;
	fan.hwmon = hwmon_device_register_with_info(&pdev->dev, "ideapad_ec_fan", NULL, &fan_chip,
						    heat_groups);
	if (IS_ERR(fan.hwmon)) {
		stop_clock_limits();
		return PTR_ERR(fan.hwmon);
	}
	return 0;
}

static void fan_remove(struct platform_device *pdev)
{
	hwmon_device_unregister(fan.hwmon);
	let_go(true);
	stop_clock_limits();
}

static void fan_shutdown(struct platform_device *pdev)
{
	let_go(true);
}

/* The fan stays automatic after the resume, until the user chooses a speed again. */
static int fan_suspend(struct device *dev)
{
	let_go(false);
	return 0;
}

/* Only a fan that could not be given back is still held here, and it must be watched. */
static int fan_resume(struct device *dev)
{
	guard(mutex)(&fan.lock);
	if (fan.policy.target)
		schedule_delayed_work(&fan.round, 0);
	return 0;
}

static DEFINE_SIMPLE_DEV_PM_OPS(fan_pm, fan_suspend, fan_resume);

static struct platform_driver fan_driver = {
	.probe = fan_probe,
	.remove = fan_remove,
	.shutdown = fan_shutdown,
	.driver = {
		.name = "ideapad_ec_fan",
		.pm = pm_sleep_ptr(&fan_pm),
	},
};

/* A BIOS update may change the commands, so each version is added after a test on it. */
static const struct dmi_system_id tested_machines[] = {
	{
		.matches = {
			DMI_EXACT_MATCH(DMI_SYS_VENDOR, "LENOVO"),
			DMI_EXACT_MATCH(DMI_PRODUCT_NAME, "83MM"),
			DMI_EXACT_MATCH(DMI_BIOS_VERSION, "QBCN29WW"),
			DMI_EXACT_MATCH(DMI_EC_FIRMWARE_RELEASE, "1.26"),
		},
	},
	{ }
};
MODULE_DEVICE_TABLE(dmi, tested_machines);

static struct platform_device *fan_device;

static int __init ideapad_ec_fan_init(void)
{
	int err;

	if (!dmi_check_system(tested_machines)) {
		pr_info("not tested on this model and BIOS version\n");
		return -ENODEV;
	}
	mutex_init(&fan.lock);
	INIT_DELAYED_WORK(&fan.round, one_round);
	fan_policy_release(&fan.policy);

	err = platform_driver_register(&fan_driver);
	if (err)
		return err;
	fan_device = platform_device_register_simple(fan_driver.driver.name, PLATFORM_DEVID_NONE,
						     NULL, 0);
	if (IS_ERR(fan_device)) {
		platform_driver_unregister(&fan_driver);
		return PTR_ERR(fan_device);
	}
	return 0;
}

static void __exit ideapad_ec_fan_exit(void)
{
	platform_device_unregister(fan_device);
	platform_driver_unregister(&fan_driver);
}

module_init(ideapad_ec_fan_init);
module_exit(ideapad_ec_fan_exit);

MODULE_AUTHOR("@klock.mt");
MODULE_DESCRIPTION("Fan speed of the Lenovo IdeaPad Slim 3 15ARP10");
MODULE_LICENSE("GPL");

// SPDX-License-Identifier: GPL-2.0-or-later
/* Limits the clock of every CPU through the kernel's frequency requests. */
#define pr_fmt(fmt) KBUILD_MODNAME ": " fmt

#include <linux/cpu.h>
#include <linux/cpufreq.h>
#include <linux/mutex.h>
#include <linux/pm_qos.h>

#include "cpu_clock.h"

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

void cpu_clock_set_percent(int percent)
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

int cpu_clock_start(void)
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

void cpu_clock_stop(void)
{
	unsigned int cpu;

	cpufreq_unregister_notifier(&cpufreq_policy_block, CPUFREQ_POLICY_NOTIFIER);
	for_each_possible_cpu(cpu)
		remove_clock_limit(cpu);
}

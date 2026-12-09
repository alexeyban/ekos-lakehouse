-- EKOS RFC 0284: the history database's timekeeping, moved back so one pass of the jobs aggregates.
-- oVirt's own insert_timekeeping_values.sql sets lastHourAggr to an hour ago and lastDayAggr to a day
-- ago, which on a fresh install means "nothing to aggregate yet":
--   HourlyTimeKeepingJob runs AggregationToHourly only when
--     TalendDate.diffDate(context.runTime, context.lastHourAggr, "HH") >= 2 (else it warns);
--   DailyTimeKeepingJob likewise by day.
-- A sandbox setting, copied into the run's manifest with the plan.
UPDATE history_configuration SET var_datetime = date_trunc('hour', now()) - interval '3 hour'
 WHERE var_name = 'lastHourAggr';
UPDATE history_configuration SET var_datetime = date_trunc('day', now()) - interval '2 day'
 WHERE var_name = 'lastDayAggr';

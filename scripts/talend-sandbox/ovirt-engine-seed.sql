-- EKOS RFC 0284: the engine-side state oVirt DWH's jobs read, for the Linux sandbox. A running
-- oVirt engine holds these rows; ovirt-engine (not this repository) creates them. Each row is a
-- sandbox setting, written down with the query that reads it, and copied into the run's manifest
-- with the plan. The relations themselves come from `talend gen-inputs --create-in engine`
-- (create.sql, run before this file), with the columns the jobs read and write.

-- MinimalVersionCheck: `select distinct 'ovirtMinimalETL', option_value from vdc_options where
-- option_name = 'MinimalETLVersion'`. The job parses a version, and its own etlVersion is 4.5.0
-- (packaging/setup/.../check_etl.py reads the same option).
INSERT INTO vdc_options (option_name, option_value) VALUES ('MinimalETLVersion', '4.5.0');
-- HistoryETL: `SELECT option_value FROM vdc_options WHERE option_name = 'DisconnectDwh'`;
-- packaging/setup/.../dwh.py sets it to 0 while the DWH may run.
INSERT INTO vdc_options (option_name, option_value) VALUES ('DisconnectDwh', '0');

-- SampleTimeKeepingJob, HostConfigCheck, OsEnumUpdate, ValidateInstallation read these by name.
-- SampleTimeKeepingJob samples only when the engine's heartBeat (read as lastStatisticsUpdate) is
-- later than lastSampling (its RUN_IF: dateCompare(lastStatisticsUpdate, lastSampling) > 0): the
-- engine beats now, and was last sampled an hour ago.
INSERT INTO dwh_history_timekeeping (var_name, var_value, var_datetime) VALUES
    ('heartBeat', NULL, now()),
    ('lastSampling', NULL, date_trunc('hour', now()) - interval '1 hour'),
    ('lastErrorSent', NULL, '2000-01-01 00:00:00'),
    ('timesFailed', '0', NULL),
    ('lastFullHostCheck', NULL, '2000-01-01 00:00:00'),
    ('lastOsinfoUpdate', NULL, '2000-01-01 00:00:00'),
    ('lastOsinfoSync', NULL, '2000-01-01 00:00:00'),
    ('dwhHostname', 'ekos-sandbox', NULL),
    ('dwhUuid', '00000000-0000-0000-0000-000000000001', NULL);

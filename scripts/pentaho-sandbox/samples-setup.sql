-- EKOS RFC 0282: the two tables the Pentaho samples' enabled gold models write. The samples write
-- them into PDI's H2 SampleData; the sandbox points those connections at PostgreSQL, so the tables
-- are created here with the columns each Table output writes (the stream's fields, their Kettle types).
CREATE TABLE check_sequence (pid bigint, val text, sequence bigint);
CREATE TABLE customers_populate (
  id bigint, name text, firstname text, zip bigint, city text, birthdate timestamp,
  street text, housenr bigint, statecode text, state text
);

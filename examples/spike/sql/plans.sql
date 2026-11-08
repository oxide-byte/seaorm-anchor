set search_path = spike;
\echo ### Q1 view: filter by latest name, select id+name only
explain (analyze, costs off, timing off, summary on) select vs_id, name from lvs_vessel where name = 'Vessel 4999 v4';
\echo ### Q2 view: same filter, select all columns
explain (analyze, costs off, timing off, summary on) select * from lvs_vessel where name = 'Vessel 4999 v4';
\echo ### Q3 hand-written rewrite of Q1
explain (analyze, costs off, timing off, summary on) select v.vs_id, n.value from vs_vessel v join vs_nam_vessel_name n on n.vs_id = v.vs_id and upper_inf(n.valid_during) where n.value = 'Vessel 4999 v4';
\echo ### Q4 view: year_built range + order by name limit 20, all columns
explain (analyze, costs off, timing off, summary on) select * from lvs_vessel where year_built between 1950 and 1952 order by name limit 20;
\echo ### Q5 view: filter by knot value, id only
explain (analyze, costs off, timing off, summary on) select vs_id from lvs_vessel where vessel_type = 'Trawler' and year_built = 1950;
\echo ### Q6 view: first 50 by id, all columns
explain (analyze, costs off, timing off, summary on) select * from lvs_vessel order by vs_id limit 50;
\echo ### Q7 view: find by id, all columns
explain (analyze, costs off, timing off, summary on) select * from lvs_vessel where vs_id = 4999;
\echo ### Q8 point-in-time function, find by id
explain (analyze, costs off, timing off, summary on) select * from pvs_vessel('1975-06-01') where vs_id = 4999;
\echo ### Q9 point-in-time function, filter by name
explain (analyze, costs off, timing off, summary on) select * from pvs_vessel('1975-06-01') where name = 'Vessel 4999 v4';
\echo ### Q10 view: full scan count
explain (analyze, costs off, timing off, summary on) select count(*) from lvs_vessel;

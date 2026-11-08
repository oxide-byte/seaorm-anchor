set search_path = spike;
-- 1000 harbours, 100k vessels, 1..4 names per vessel, 1..2 types/home ports
insert into hb_harbour(metadata_source) select 'seed' from generate_series(1,1000);
insert into hb_nam_harbour_name(hb_id, value, valid_during)
select hb_id, 'Harbour ' || hb_id, tstzrange('1900-01-01', null) from hb_harbour;
insert into vs_vessel(metadata_source) select 'seed' from generate_series(1,100000);

insert into vs_nam_vessel_name(vs_id, value, valid_during)
select vs_id, 'Vessel ' || vs_id || ' v' || k,
       tstzrange(timestamptz '1960-01-01' + (k-1) * interval '5 years',
                 case when k = n then null else timestamptz '1960-01-01' + k * interval '5 years' end)
from (select vs_id, 1 + (vs_id % 4) as n from vs_vessel) v, generate_series(1,4) k where k <= n;

insert into vs_blt_vessel_year_built(vs_id, value) select vs_id, 1930 + (vs_id % 90) from vs_vessel;

insert into vs_typ_vessel_type(vs_id, vty_id, valid_during)
select vs_id, ((vs_id + k) % 3 + 1)::smallint,
       tstzrange(timestamptz '1960-01-01' + (k-1) * interval '12 years',
                 case when k = n then null else timestamptz '1960-01-01' + k * interval '12 years' end)
from (select vs_id, 1 + (vs_id % 2) as n from vs_vessel) v, generate_series(1,2) k where k <= n;

insert into vs_is_home_port_of_hb(vs_id, hb_id, valid_during)
select vs_id, ((vs_id * 7 + k) % 1000 + 1),
       tstzrange(timestamptz '1960-01-01' + (k-1) * interval '8 years',
                 case when k = n then null else timestamptz '1960-01-01' + k * interval '8 years' end)
from (select vs_id, 1 + (vs_id % 2) as n from vs_vessel) v, generate_series(1,2) k where k <= n;
analyze;

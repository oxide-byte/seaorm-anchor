-- Spike schema: hand-written per scope §5.1 naming. Throwaway.
create extension if not exists btree_gist;
drop schema if exists spike cascade;
create schema spike;
set search_path = spike;

-- Knot
create table vty_vessel_type (
    vty_id smallint constraint pk_vty_vessel_type primary key,
    value  text not null constraint ux_vty_vessel_type_value unique
);
insert into vty_vessel_type values (1, 'Trawler'), (2, 'Purse seiner'), (3, 'Longliner');

-- Anchors
create table vs_vessel (
    vs_id bigint generated always as identity constraint pk_vs_vessel primary key,
    metadata_batch bigint, metadata_source text,
    metadata_loaded_at timestamptz not null default now()
);
create table hb_harbour (
    hb_id bigint generated always as identity constraint pk_hb_harbour primary key,
    metadata_batch bigint, metadata_source text,
    metadata_loaded_at timestamptz not null default now()
);

-- Historized attribute
create table vs_nam_vessel_name (
    vs_id bigint not null constraint fk_vs_nam_vessel_name_vs_id references vs_vessel,
    value text not null,
    valid_during tstzrange not null,
    metadata_batch bigint, metadata_source text,
    metadata_loaded_at timestamptz not null default now(),
    constraint pk_vs_nam_vessel_name primary key (vs_id, valid_during without overlaps),
    constraint ck_vs_nam_vessel_name_valid check (not isempty(valid_during) and not lower_inf(valid_during))
);
create unique index ux_vs_nam_vessel_name_open on vs_nam_vessel_name (vs_id) where upper_inf(valid_during);
create index ix_vs_nam_vessel_name_value on vs_nam_vessel_name (value) where upper_inf(valid_during);

create table hb_nam_harbour_name (
    hb_id bigint not null constraint fk_hb_nam_harbour_name_hb_id references hb_harbour,
    value text not null,
    valid_during tstzrange not null,
    metadata_batch bigint, metadata_source text,
    metadata_loaded_at timestamptz not null default now(),
    constraint pk_hb_nam_harbour_name primary key (hb_id, valid_during without overlaps),
    constraint ck_hb_nam_harbour_name_valid check (not isempty(valid_during) and not lower_inf(valid_during))
);
create unique index ux_hb_nam_harbour_name_open on hb_nam_harbour_name (hb_id) where upper_inf(valid_during);

-- Static attribute
create table vs_blt_vessel_year_built (
    vs_id bigint constraint pk_vs_blt_vessel_year_built primary key
        constraint fk_vs_blt_vessel_year_built_vs_id references vs_vessel,
    value integer not null,
    metadata_batch bigint, metadata_source text,
    metadata_loaded_at timestamptz not null default now()
);
create index ix_vs_blt_vessel_year_built_value on vs_blt_vessel_year_built (value);

-- Knotted historized attribute
create table vs_typ_vessel_type (
    vs_id bigint not null constraint fk_vs_typ_vessel_type_vs_id references vs_vessel,
    vty_id smallint not null constraint fk_vs_typ_vessel_type_vty_id references vty_vessel_type,
    valid_during tstzrange not null,
    metadata_batch bigint, metadata_source text,
    metadata_loaded_at timestamptz not null default now(),
    constraint pk_vs_typ_vessel_type primary key (vs_id, valid_during without overlaps),
    constraint ck_vs_typ_vessel_type_valid check (not isempty(valid_during) and not lower_inf(valid_during))
);
create unique index ux_vs_typ_vessel_type_open on vs_typ_vessel_type (vs_id) where upper_inf(valid_during);
create index ix_vs_typ_vessel_type_vty_id on vs_typ_vessel_type (vty_id) where upper_inf(valid_during);

-- Historized tie: a vessel has one home port at a time (vessel is the identifier role)
create table vs_is_home_port_of_hb (
    vs_id bigint not null constraint fk_vs_is_home_port_of_hb_vs_id references vs_vessel,
    hb_id bigint not null constraint fk_vs_is_home_port_of_hb_hb_id references hb_harbour,
    valid_during tstzrange not null,
    metadata_batch bigint, metadata_source text,
    metadata_loaded_at timestamptz not null default now(),
    constraint pk_vs_is_home_port_of_hb primary key (vs_id, valid_during without overlaps),
    constraint ck_vs_is_home_port_of_hb_valid check (not isempty(valid_during) and not lower_inf(valid_during))
);
create unique index ux_vs_is_home_port_of_hb_open on vs_is_home_port_of_hb (vs_id) where upper_inf(valid_during);
create index ix_vs_is_home_port_of_hb_hb_id on vs_is_home_port_of_hb (hb_id) where upper_inf(valid_during);

-- Latest view: open row per attribute, NULL where none
create view lvs_vessel as
select v.vs_id,
       nam.value   as name,
       blt.value   as year_built,
       vty.value   as vessel_type,
       hp.hb_id    as home_port_id
from vs_vessel v
left join vs_nam_vessel_name nam on nam.vs_id = v.vs_id and upper_inf(nam.valid_during)
left join vs_blt_vessel_year_built blt on blt.vs_id = v.vs_id
left join vs_typ_vessel_type typ on typ.vs_id = v.vs_id and upper_inf(typ.valid_during)
left join vty_vessel_type vty on vty.vty_id = typ.vty_id
left join vs_is_home_port_of_hb hp on hp.vs_id = v.vs_id and upper_inf(hp.valid_during);

-- Point-in-time function. Objects are schema-qualified: SQL functions run with the caller's
-- search_path, and a SET clause would prevent inlining.
create function pvs_vessel(ts timestamptz)
returns table (vs_id bigint, name text, year_built integer, vessel_type text, home_port_id bigint)
language sql stable as $$
select v.vs_id, nam.value, blt.value, vty.value, hp.hb_id
from spike.vs_vessel v
left join spike.vs_nam_vessel_name nam on nam.vs_id = v.vs_id and nam.valid_during @> ts
left join spike.vs_blt_vessel_year_built blt on blt.vs_id = v.vs_id
left join spike.vs_typ_vessel_type typ on typ.vs_id = v.vs_id and typ.valid_during @> ts
left join spike.vty_vessel_type vty on vty.vty_id = typ.vty_id
left join spike.vs_is_home_port_of_hb hp on hp.vs_id = v.vs_id and hp.valid_during @> ts
$$;

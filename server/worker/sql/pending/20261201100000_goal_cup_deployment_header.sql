-- Goal Cup Proxy: the staging Worker names its deployment in a header (2026-12-01).
--
-- Both upload Workers call PostgREST with a Supabase secret key, and every secret key acts as
-- service_role. goal_cup_tracer.caller_is_staging() looked only at the JWT role
-- (goal_cup_ingest_staging), so it was false for both, and the staging Worker worked as production:
-- its test approval was refused, its opens found no event, and its cron read production runs.
-- The staging Worker (STAGING=on) now sends the request header x-goalcup-deployment: staging on
-- every call, and caller_is_staging() reads it. The role test stays for a caller that still carries
-- that role. Only a key holder can set the header, and every key that may call these functions acts
-- as service_role already.
--
-- goal_cup_upload_approve_device (the staging test approval) is granted to service_role too. Its body
-- is unchanged: it answers 'forbidden' unless caller_is_staging(), and approves only synthetic test
-- members on staging requests.
--
-- One function body replaced (same signature) and one grant added. No table or row changes.

CREATE OR REPLACE FUNCTION goal_cup_tracer.caller_is_staging() RETURNS boolean
LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp
AS $$
  SELECT coalesce(nullif(current_setting('request.headers', true), '')::jsonb ->> 'x-goalcup-deployment', '') = 'staging'
      OR coalesce(nullif(current_setting('request.jwt.claims', true), '')::jsonb ->> 'role', '') = 'goal_cup_ingest_staging'
$$;

GRANT EXECUTE ON FUNCTION public.goal_cup_upload_approve_device(text, text, boolean, text) TO service_role;

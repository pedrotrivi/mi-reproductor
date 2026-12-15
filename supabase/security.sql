-- ===========================================================================
-- Endurecimiento de escritura en Supabase
--
-- Qué cambia:
--   · `anon` (la clave publishable, que va dentro del APK) pasa a SOLO LECTURA
--     en `user_progress` y `episode_progress`.
--   · `authenticated` (cualquier JWT firmado por el proyecto) conserva ALL.
--   · `service_role` / secret key conserva ALL.
--
-- Qué NO cambia: el catálogo (`media`, `sources`) y `app_config` siguen siendo
-- de lectura pública; los magnets se siguen sirviendo a los clientes.
--
-- OJO: si la app Android guarda el progreso con la clave publishable, dejará de
-- guardar. Antes de aplicar esto, asegúrate de que usa otra vía (secret key en
-- el servidor, un JWT propio o una Edge Function). Para revertir, ejecuta el
-- bloque «ROLLBACK» del final.
-- ===========================================================================

begin;

-- ---------------------------------------------------------------------------
-- Progreso: leer sí, escribir no (para anon)
-- ---------------------------------------------------------------------------

drop policy if exists user_progress_public_all on public.user_progress;
drop policy if exists episode_progress_public_all on public.episode_progress;

-- `anon` conserva la lectura (el escritorio muestra "Continuar viendo").
create policy user_progress_anon_read on public.user_progress
  for select to anon using (true);

create policy episode_progress_anon_read on public.episode_progress
  for select to anon using (true);

-- Un JWT firmado (authenticated) sí puede escribir, con las políticas previas.
create policy user_progress_auth_all on public.user_progress
  for all to authenticated using (true) with check (true);

create policy episode_progress_auth_all on public.episode_progress
  for all to authenticated using (true) with check (true);

revoke insert, update, delete, truncate, references, trigger
  on public.user_progress, public.episode_progress
  from anon;

grant select on public.user_progress, public.episode_progress to anon;

-- ---------------------------------------------------------------------------
-- Nadie necesita TRUNCATE desde el cliente (salta RLS y vacía la tabla)
-- ---------------------------------------------------------------------------

revoke truncate, references, trigger
  on public.media, public.sources, public.app_config
  from anon, authenticated;

-- La vista necesita seguir siendo legible.
grant select on public.catalog_json to anon, authenticated;

commit;

-- ---------------------------------------------------------------------------
-- ROLLBACK (pega esto solo si quieres volver al estado anterior)
-- ---------------------------------------------------------------------------
--
-- begin;
-- drop policy if exists user_progress_anon_read on public.user_progress;
-- drop policy if exists episode_progress_anon_read on public.episode_progress;
-- drop policy if exists user_progress_auth_all on public.user_progress;
-- drop policy if exists episode_progress_auth_all on public.episode_progress;
-- create policy user_progress_public_all on public.user_progress
--   for all to anon, authenticated using (true) with check (true);
-- create policy episode_progress_public_all on public.episode_progress
--   for all to anon, authenticated using (true) with check (true);
-- grant insert, update, delete on public.user_progress, public.episode_progress
--   to anon, authenticated;
-- commit;

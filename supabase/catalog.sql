-- ===========================================================================
-- Vista de catálogo para CineVault de escritorio (mi-reproductor)
-- Esquema public del catálogo.
--
-- NO crea ni modifica tablas: solo añade una vista de lectura sobre `media` y
-- `sources`, que ya usa la app Android. Es seguro ejecutarla tal cual.
--
-- La app la consume en:  <SUPABASE_URL>/rest/v1/catalog_json
-- PostgREST limita a 1000 filas; el backend del escritorio pagina solo
-- (limit/offset) cuando la URL contiene /rest/v1/.
-- ===========================================================================

-- ---------------------------------------------------------------------------
-- Vista puente: { tmdbId, mediaType, title, sources[] }
-- ---------------------------------------------------------------------------
--
-- Traduce el esquema real al JSON que ya entiende `normalizeCatalog`:
--   quality 4K/1080p/720p/SD  -> "4K Remux"/"2160p"/"1080p"/"720p"/"SD"
--   size_gb 7.67              -> "7.67 GB"
--   languages ['es','en']     -> "Castellano 5.1" | "Dual"
--   hdr/audioCodec            -> deducidos del nombre del release
--   season/episode            -> prefijo "S01E02 · " en el label

create or replace view public.catalog_json
with (security_invoker = on) as
with unique_sources as (
  -- 19 filas comparten info_hash con otra del mismo título: nos quedamos con la
  -- de mayor tamaño (si `dedupe_key` no las cubrió en su momento).
  select distinct on (s.media_id, s.info_hash) s.*
  from public.sources s
  order by s.media_id, s.info_hash, s.size_gb desc nulls last
)
select
  m.tmdb_id    as "tmdbId",
  m.media_type as "mediaType",
  m.title,
  jsonb_agg(
    jsonb_build_object(
      'id', u.id::text,
      'label',
        -- Las columnas season/episode no son fiables (el scraper metió 1x1 en
        -- todo un pack); el episodio real está en el nombre del release.
        case
          when substring(u.title from '[Ss][0-9]{2}[Ee][0-9]{2}') is not null
            then upper(substring(u.title from '[Ss][0-9]{2}[Ee][0-9]{2}')) || ' · ' || u.title
          else u.title
        end,
      'quality',
        case lower(u.quality)
          when '4k' then '4K Remux'
          when '2160p' then '2160p'
          when '1080p' then '1080p'
          when '720p' then '720p'
          else 'SD'
        end,
      'hdr',
        case
          when u.title ~* '\mdv\M|dolby.?vision' then 'Dolby Vision'
          when u.title ~* 'hdr' then 'HDR10'
          else 'SDR'
        end,
      'audio',
        case
          when 'es' = any(coalesce(u.languages, '{}')) then 'Castellano 5.1'
          else 'Dual'
        end,
      'audioCodec',
        case
          when u.title ~* 'truehd' and u.title ~* 'atmos' then 'TrueHD Atmos'
          when u.title ~* 'truehd' then 'TrueHD'
          when u.title ~* 'dts.?x' then 'DTS:X'
          when u.title ~* 'dts.?hd' then 'DTS-HD MA'
          when u.title ~* '\mdts\M' then 'DTS'
          when u.title ~* 'atmos' then 'Atmos'
          when u.title ~* 'ddp|dd\+|eac3' then 'DD+'
          when u.title ~* 'ac3|\mdd\M' then 'AC3'
          when u.title ~* 'flac' then 'FLAC'
          when u.title ~* 'aac' then 'AAC'
          else null
        end,
      -- Temporada/episodio del propio release. Las columnas de la tabla no
      -- sirven: un pack entero quedó guardado como 1x1.
      'season',  substring(u.title from '[Ss]([0-9]{1,2})[Ee][0-9]{1,3}')::int,
      'episode', substring(u.title from '[Ss][0-9]{1,2}[Ee]([0-9]{1,3})')::int,
      'size',
        case
          when u.size_gb is null then '—'
          else trim_scale(round(u.size_gb, 2))::text || ' GB'
        end,
      'uri', u.magnet
    )
    order by u.size_gb desc nulls last
  ) as sources
from public.media m
join unique_sources u on u.media_id = m.id
group by m.tmdb_id, m.media_type, m.title;

-- PostgREST expone la vista en cuanto existe; hay que dar permiso de lectura.
grant select on public.catalog_json to anon, authenticated;

-- ---------------------------------------------------------------------------
-- Comprobación rápida (pega solo esto para ver el resultado)
-- ---------------------------------------------------------------------------
--
-- select jsonb_pretty(to_jsonb(c)) from public.catalog_json c where c."tmdbId" = 603;

-- ---------------------------------------------------------------------------
-- Seguridad (opcional, NO ejecutar sin decisión tomada)
-- ---------------------------------------------------------------------------
--
-- Hoy la clave publishable (la que viaja dentro del APK) lee TODAS las tablas:
-- `sources` (magnets), `user_progress` y `app_config`. Cerrarlo implica:
--
--   1. Activar RLS y una política de lectura por tabla para `anon`.
--   2. Como la app Android escribe progreso con esa misma clave (o con una
--      secret embebida), revisa primero qué usa antes de cerrar escrituras.
--
-- Esbozo (ajusta si decides cerrarlo):
--
--   alter table public.media         enable row level security;
--   alter table public.sources       enable row level security;
--   alter table public.user_progress enable row level security;
--   alter table public.app_config    enable row level security;
--
--   create policy media_read  on public.media   for select to anon using (true);
--   create policy fuente_read on public.sources for select to anon using (true);
--
--   -- Progreso: solo el dueño. Sin login no hay dueño, así que esto lo deja
--   -- vacío para `anon` y obliga a firmar un JWT con el perfil.
--   create policy progreso_read on public.user_progress
--     for select to authenticated
--     using (profile_name = (auth.jwt() ->> 'profile'));

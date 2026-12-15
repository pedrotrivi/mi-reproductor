#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Sincroniza el catálogo NBX a SQLite y opcionalmente exporta JSON para TRVL."""

from __future__ import annotations

import json
import os
import sqlite3
import sys

import nbxsync
from nbxsync import SyncError, normalize_code, sync


def load_boot(path: str) -> dict:
    with open(path, "r", encoding="utf-8") as fh:
        d = json.load(fh)
    if not d.get("f") or not d.get("m"):
        raise SyncError("sync.json necesita «f» (huella) y «m» (espejos)")
    boot = {
        "f": str(d["f"]),
        "m": [str(x) for x in d["m"]],
        "c": normalize_code(d.get("c") or ""),
        "ku": [str(x) for x in (d.get("ku") or []) if x],
    }
  # Campos opcionales para el resolver (no los usa nbxsync).
    if d.get("r"):
        boot["r"] = str(d["r"]).strip()
    if d.get("rs"):
        boot["rs"] = str(d["rs"]).strip()
    return boot


def _fmt_size(value) -> str:
    try:
        n = int(value)
    except (TypeError, ValueError):
        return "—"
    if n <= 0:
        return "—"
    gib = n / (1024**3)
    if gib >= 10:
        return f"{gib:.1f} GB"
    if gib >= 1:
        return f"{gib:.2f} GB"
    mib = n / (1024**2)
    return f"{mib:.0f} MB"


def _parse_mediainfo(raw):
    if not raw:
        return {}
    if isinstance(raw, dict):
        return raw
    try:
        return json.loads(raw)
    except (TypeError, ValueError):
        return {}


def _link_label(link: dict, index: int) -> str:
    for key in ("filename", "info", "fragment", "raw_quality", "quality"):
        text = str(link.get(key) or "").strip()
        if text and text.lower() not in {"0", "sd"}:
            return text[:160]
    return f"Nebula {index + 1}"


def _link_source(link: dict, index: int, tmdb_id: int, season=None, episode=None) -> dict | None:
    uri = str(link.get("url") or "").strip()
    if not uri:
        return None
    mi = _parse_mediainfo(link.get("mediainfo"))
    video = mi.get("video") if isinstance(mi.get("video"), dict) else {}
    hdr = str(link.get("hdr") or video.get("hdr") or "").strip()
    out = {
        "id": f"nbx-{tmdb_id}-{link.get('id', index)}",
        "label": _link_label(link, index),
        "quality": str(link.get("quality") or mi.get("resolution") or "").strip(),
        "hdr": hdr,
        "audio": str(link.get("audio") or "").strip(),
        "size": _fmt_size(link.get("file_size")),
        "uri": uri,
    }
    if season is not None:
        out["season"] = int(season)
    if episode is not None:
        out["episode"] = int(episode)
    info_hash = str(link.get("info_hash") or link.get("infohash") or "").strip()
    if info_hash:
        out["infoHash"] = info_hash
    return out


def export_catalog(db_path: str) -> dict:
    if not os.path.isfile(db_path):
        raise SyncError("No hay base de datos de catálogo; sincroniza primero")
    conn = sqlite3.connect(db_path)
    conn.row_factory = sqlite3.Row
    try:
        meta = dict(conn.execute("SELECT key, value FROM _nebula_meta").fetchall())
        titles_t = meta.get("titles_table")
        movie_t = meta.get("movie_links_table")
        episode_t = meta.get("episode_links_table")
        if not titles_t:
            raise SyncError("La base local no parece un catálogo Nebula")

        by_tmdb: dict[int, dict] = {}

        def bucket(tmdb_id: int, media_type: str, title: str):
            row = by_tmdb.get(tmdb_id)
            if row is None:
                row = {
                    "tmdbId": tmdb_id,
                    "mediaType": "tv" if media_type == "series" else "movie",
                    "title": title,
                    "sources": [],
                }
                by_tmdb[tmdb_id] = row
            return row

        title_rows = conn.execute(
            f'SELECT id, tmdb_id, media_type, title FROM "{titles_t}" WHERE tmdb_id > 0'
        ).fetchall()

        title_by_id = {int(r["id"]): r for r in title_rows}

        if movie_t:
            for link in conn.execute(f'SELECT * FROM "{movie_t}"'):
                link = dict(link)
                tid = int(link.get("title_id") or 0)
                t = title_by_id.get(tid)
                if not t:
                    continue
                src = _link_source(link, len(by_tmdb.get(int(t["tmdb_id"]), {}).get("sources", [])), int(t["tmdb_id"]))
                if src:
                    bucket(int(t["tmdb_id"]), t["media_type"], t["title"])["sources"].append(src)

        if episode_t:
            for link in conn.execute(f'SELECT * FROM "{episode_t}"'):
                link = dict(link)
                tid = int(link.get("title_id") or 0)
                t = title_by_id.get(tid)
                if not t:
                    continue
                season = link.get("season")
                episode = link.get("episode")
                tmdb_id = int(t["tmdb_id"])
                src = _link_source(
                    link,
                    len(bucket(tmdb_id, t["media_type"], t["title"])["sources"]),
                    tmdb_id,
                    season=season,
                    episode=episode,
                )
                if src:
                    bucket(tmdb_id, t["media_type"], t["title"])["sources"].append(src)

        entries = [row for row in by_tmdb.values() if row.get("sources")]
        entries.sort(key=lambda e: (e.get("title") or "").lower())
        movies = sum(1 for e in entries if e.get("mediaType") == "movie")
        series = sum(1 for e in entries if e.get("mediaType") == "tv")
        links = sum(len(e["sources"]) for e in entries)
        return {
            "version": 1,
            "entries": entries,
            "stats": {"movies": movies, "series": series, "links": links},
        }
    finally:
        conn.close()


def export_title(db_path: str, tmdb_id: int) -> dict:
    """Fuentes de un solo TMDB id. No carga el catálogo entero."""
    if not os.path.isfile(db_path):
        raise SyncError("No hay base de datos de catálogo; sincroniza primero")
    conn = sqlite3.connect(db_path)
    conn.row_factory = sqlite3.Row
    try:
        meta = dict(conn.execute("SELECT key, value FROM _nebula_meta").fetchall())
        titles_t = meta.get("titles_table")
        movie_t = meta.get("movie_links_table")
        episode_t = meta.get("episode_links_table")
        if not titles_t:
            raise SyncError("La base local no parece un catálogo Nebula")

        title = conn.execute(
            f'SELECT id, tmdb_id, media_type, title FROM "{titles_t}" WHERE CAST(tmdb_id AS INTEGER) = ? LIMIT 1',
            (tmdb_id,),
        ).fetchone()
        if title is None and movie_t:
            title = conn.execute(
                f'''SELECT t.id, t.tmdb_id, t.media_type, t.title
                    FROM "{titles_t}" t
                    JOIN "{movie_t}" l ON l.title_id = t.id
                    WHERE CAST(l.tmdb_id AS INTEGER) = ? LIMIT 1''',
                (tmdb_id,),
            ).fetchone()
        if title is None:
            return {"version": 1, "entries": []}

        media = title["media_type"]
        entry = {
            "tmdbId": int(title["tmdb_id"] or tmdb_id),
            "mediaType": "tv" if media == "series" else "movie",
            "title": title["title"],
            "sources": [],
        }
        title_ids = [int(title["id"])]
        if movie_t:
            for link in conn.execute(
                f'SELECT * FROM "{movie_t}" WHERE title_id = ? OR CAST(tmdb_id AS INTEGER) = ?',
                (int(title["id"]), tmdb_id),
            ):
                src = _link_source(dict(link), len(entry["sources"]), entry["tmdbId"])
                if src:
                    entry["sources"].append(src)
        if episode_t:
            placeholders = ",".join("?" for _ in title_ids)
            for link in conn.execute(
                f'SELECT * FROM "{episode_t}" WHERE title_id IN ({placeholders}) OR CAST(tmdb_id AS INTEGER) = ?',
                (*title_ids, tmdb_id),
            ):
                row = dict(link)
                src = _link_source(
                    row,
                    len(entry["sources"]),
                    entry["tmdbId"],
                    season=row.get("season"),
                    episode=row.get("episode"),
                )
                if src:
                    entry["sources"].append(src)
        entries = [entry] if entry["sources"] else []
        return {"version": 1, "entries": entries}
    finally:
        conn.close()


def catalog_stats(db_path: str) -> dict:
    if not os.path.isfile(db_path):
        return {"movies": 0, "series": 0, "links": 0}
    conn = sqlite3.connect(db_path)
    try:
        meta = dict(conn.execute("SELECT key, value FROM _nebula_meta").fetchall())
        titles_t = meta.get("titles_table")
        movie_t = meta.get("movie_links_table")
        episode_t = meta.get("episode_links_table")
        movies = series = links = 0
        if titles_t and movie_t:
            movies = conn.execute(
                f'''SELECT COUNT(*) FROM "{titles_t}" t
                    WHERE t.media_type = 'movie'
                      AND EXISTS (SELECT 1 FROM "{movie_t}" l WHERE l.title_id = t.id)'''
            ).fetchone()[0]
            links += conn.execute(f'SELECT COUNT(*) FROM "{movie_t}"').fetchone()[0]
        if titles_t and episode_t:
            series = conn.execute(
                f'''SELECT COUNT(*) FROM "{titles_t}" t
                    WHERE t.media_type = 'series'
                      AND EXISTS (SELECT 1 FROM "{episode_t}" l WHERE l.title_id = t.id)'''
            ).fetchone()[0]
            links += conn.execute(f'SELECT COUNT(*) FROM "{episode_t}"').fetchone()[0]
        return {"movies": movies, "series": series, "links": links}
    finally:
        conn.close()


def main(argv: list[str]) -> int:
    if len(argv) < 3:
        print(
            "Uso: sync_cli.py <sync.json> <catalog.sqlite> [--export-only]",
            file=sys.stderr,
        )
        return 2
    sync_path = os.path.abspath(argv[1])
    db_path = os.path.abspath(argv[2])
    export_only = "--export-only" in argv[3:]
    tmdb_id = None
    if "--tmdb" in argv:
        try:
            tmdb_id = int(argv[argv.index("--tmdb") + 1])
        except (IndexError, ValueError):
            print(json.dumps({"ok": False, "error": "falta el id de TMDB"}))
            return 2

    if tmdb_id is not None:
        try:
            payload = export_title(db_path, tmdb_id)
            print(json.dumps({"ok": True, "catalog": payload}, ensure_ascii=False))
            return 0
        except SyncError as exc:
            print(json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False))
            return 1
        except Exception as exc:  # pragma: no cover
            print(json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False))
            return 1

    if not os.path.isfile(sync_path):
        print(json.dumps({"ok": False, "error": f"No existe {sync_path}"}))
        return 1

    os.makedirs(os.path.dirname(db_path) or ".", exist_ok=True)

    try:
        boot = load_boot(sync_path)
        summary = None
        if not export_only:
            code = boot.get("c") or ""
            meta, summary = sync(db_path, code, boot)
        if summary is None and not os.path.isfile(db_path):
            raise SyncError("Sincronización sin cambios y sin base previa")
        stats = catalog_stats(db_path)
        message = "Catálogo al día"
        if summary:
            message = "Catálogo actualizado"
        elif export_only:
            message = "Copia local lista"
        print(
            json.dumps(
                {
                    "ok": True,
                    "message": message,
                    "updated": summary is not None,
                    "movies": stats.get("movies", 0),
                    "series": stats.get("series", 0),
                    "links": stats.get("links", 0),
                },
                ensure_ascii=False,
            )
        )
        return 0
    except SyncError as exc:
        print(json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False))
        return 1
    except Exception as exc:  # pragma: no cover
        print(json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False))
        return 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
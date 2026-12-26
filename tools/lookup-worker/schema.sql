-- FreeTheInput sketch database (Cloudflare D1, "fti-sketches"), shared by
-- fti-lookup (the app's service) and fti-review (the private review page).
-- Paste into the database's Console once (see README.md). Safe to run again.

CREATE TABLE IF NOT EXISTS devices (
  id          INTEGER PRIMARY KEY,
  kind        TEXT NOT NULL DEFAULT 'mouse',
  name        TEXT NOT NULL,
  first_seen  INTEGER NOT NULL,
  can_dpi     INTEGER NOT NULL DEFAULT 0,
  can_buttons INTEGER NOT NULL DEFAULT 0,
  can_macros  INTEGER NOT NULL DEFAULT 0
);

-- Every name and USB ID a device is known by. Merging moves these rows.
CREATE TABLE IF NOT EXISTS device_ids (
  usb_id    TEXT NOT NULL DEFAULT '',
  name_slug TEXT NOT NULL DEFAULT '',
  device_id INTEGER NOT NULL REFERENCES devices(id),
  PRIMARY KEY (usb_id, name_slug)
);

-- One row per user (random install ID) per device, for the review page's
-- numbers. none = never saw the prompt, shown = saw it but didn't answer.
CREATE TABLE IF NOT EXISTS sightings (
  device_id   INTEGER NOT NULL REFERENCES devices(id),
  install_id  TEXT NOT NULL,
  first_seen  INTEGER NOT NULL,
  answer      TEXT NOT NULL DEFAULT 'none'
              CHECK (answer IN ('none','shown','good','wrong','not_now')),
  PRIMARY KEY (device_id, install_id)
);

CREATE TABLE IF NOT EXISTS sketches (
  id          INTEGER PRIMARY KEY,
  device_id   INTEGER NOT NULL REFERENCES devices(id),
  svg         TEXT NOT NULL,
  photo_url   TEXT,
  status      TEXT NOT NULL
              CHECK (status IN ('draft','flagged','approved','retired')),
  approved_by TEXT CHECK (approved_by IN ('votes','reviewer')),
  created_at  INTEGER NOT NULL
);

-- One current sketch per device, even if two people upload at once.
CREATE UNIQUE INDEX IF NOT EXISTS one_current_sketch ON sketches(device_id)
  WHERE status <> 'retired';

CREATE TABLE IF NOT EXISTS votes (
  sketch_id   INTEGER NOT NULL REFERENCES sketches(id),
  install_id  TEXT NOT NULL,
  vote        TEXT NOT NULL CHECK (vote IN ('good','wrong')),
  reason      TEXT,
  created_at  INTEGER NOT NULL,
  PRIMARY KEY (sketch_id, install_id)
);

CREATE TABLE IF NOT EXISTS photo_cache (
  name_slug  TEXT PRIMARY KEY,
  photos     TEXT NOT NULL,
  rejected   TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL
);

-- Requests counted per day: per address (a salted hash that changes every
-- day) and in all. Rows from earlier days are deleted.
CREATE TABLE IF NOT EXISTS rate_limits (
  bucket TEXT NOT NULL,
  day    TEXT NOT NULL,
  n      INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (bucket, day)
);

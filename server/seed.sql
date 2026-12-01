-- Sample data for local dev: `cargo run --manifest-path server/Cargo.toml -- seed`
-- (or `pnpm seed`). Fixed ids + INSERT OR IGNORE, so running it twice is harmless.
INSERT OR IGNORE INTO users (id, name, avatar_shape, avatar_glaze, avatar_pattern, created_at) VALUES
  ('seedMaya0000000000001', 'Maya',   'round-belly', 'celadon',    'dots',    CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  ('seedJordan00000000002', 'Jordan', 'tall-slim',   'terracotta', 'stripes', CAST(unixepoch('subsec') * 1000 AS INTEGER));

INSERT OR IGNORE INTO meetups (id, title, location, date, time, note, created_by, created_at) VALUES
  ('seedMeetupWheel000001', 'Wheel Throwing Night', 'Slo Slo Studio', '2026-06-20', '18:00', 'Bring comfy clothes you don''t mind getting muddy!', 'seedMaya0000000000001', CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  ('seedMeetupGlaze000002', 'Glazing Session',      'Slo Slo Studio', '2026-06-27', '14:00', NULL, 'seedJordan00000000002', CAST(unixepoch('subsec') * 1000 AS INTEGER));

INSERT OR IGNORE INTO rsvps (id, meetup_id, user_id, status, updated_at) VALUES
  ('seedRsvp0000000000001', 'seedMeetupWheel000001', 'seedMaya0000000000001',   'yes',   CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  ('seedRsvp0000000000002', 'seedMeetupWheel000001', 'seedJordan00000000002', 'maybe', CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  ('seedRsvp0000000000003', 'seedMeetupGlaze000002', 'seedJordan00000000002', 'yes',   CAST(unixepoch('subsec') * 1000 AS INTEGER));

INSERT OR IGNORE INTO comments (id, meetup_id, user_id, body, created_at) VALUES
  ('seedComment0000000001', 'seedMeetupWheel000001', 'seedJordan00000000002', 'Can''t wait, I''ve been wanting to try the wheel for ages!', CAST(unixepoch('subsec') * 1000 AS INTEGER)),
  ('seedComment0000000002', 'seedMeetupGlaze000002', 'seedMaya0000000000001', 'I finally finished my bowls — time to make them pretty.', CAST(unixepoch('subsec') * 1000 AS INTEGER));

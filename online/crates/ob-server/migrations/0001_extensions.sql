-- Trigram search. The database must have a UTF-8 ctype or pg_trgm drops Arabic letters;
-- the server checks this at boot (db::check_ctype).
CREATE EXTENSION IF NOT EXISTS pg_trgm;

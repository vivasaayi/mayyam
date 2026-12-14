-- Sample seed SQL for integration tests
CREATE TABLE IF NOT EXISTS sample_seed (
  id SERIAL PRIMARY KEY,
  name TEXT NOT NULL
);

INSERT INTO sample_seed (name)
SELECT 'seed1' WHERE NOT EXISTS (SELECT 1 FROM sample_seed WHERE name = 'seed1');

-- Creates isolated logical databases for Hospital Agent and Insurance Agent.
-- Executed automatically by the official postgres:16 entrypoint on first volume creation.

SELECT 'CREATE DATABASE carelink_hospital'
WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'carelink_hospital')\gexec

SELECT 'CREATE DATABASE carelink_insurer'
WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = 'carelink_insurer')\gexec

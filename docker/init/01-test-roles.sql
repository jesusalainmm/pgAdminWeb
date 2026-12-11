-- A non-superuser, to test that only root reaches the connections overview.
CREATE ROLE app_user LOGIN PASSWORD 'app_user';
CREATE DATABASE app_db OWNER app_user;

-- Authenticates with a client certificate on the `pgssl` server (no password).
CREATE ROLE certuser LOGIN;

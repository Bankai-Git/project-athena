\getenv app_user NORAS_DB_USER
\getenv app_password NORAS_DB_PASSWORD
CREATE ROLE :"app_user" LOGIN PASSWORD :'app_password';
GRANT CONNECT ON DATABASE noras TO :"app_user";
GRANT USAGE, CREATE ON SCHEMA public TO :"app_user";

-- The first form of the address table. From `TestGatewayRoutingPkHeal` in
-- tests/persistence_sqlite/gateway/test_session_peer_recovery.py of Hermes v1.0.8 (MIT, see test-kit/HERMES-LICENSE).
DROP TABLE IF EXISTS gateway_routing;
CREATE TABLE gateway_routing (session_key TEXT PRIMARY KEY, entry_json TEXT NOT NULL, updated_at REAL NOT NULL);
INSERT INTO gateway_routing VALUES ('agent:main:telegram:dm:1', '{"a": 1}', 2.0), ('agent:main:telegram:dm:2', '{}', 1.0);

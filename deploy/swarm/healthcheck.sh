#!/bin/sh
# Container healthcheck of the swarm service (config "healthcheck" in stack.yaml).
exec wget -q -O /dev/null http://127.0.0.1:8080/healthz

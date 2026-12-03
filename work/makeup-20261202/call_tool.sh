#!/bin/bash
# call_tool.sh <tool> <json-args>: calls hermes-tools from inside its own container; the token stays in that container.
docker --context desktop-linux exec -i noras-server-ubuntu-1-hermes-tools-1 bash -c '
body="$2"; exec 3<>/dev/tcp/127.0.0.1/8650
printf "POST /tools/%s HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer %s\r\nContent-Type: application/json\r\nContent-Length: %d\r\nConnection: close\r\n\r\n%s" "$1" "$HERMES_TOOLS_TOKEN" "${#body}" "$body" >&3
cat <&3' _ "$1" "$2" | sed '1,/^\r$/d'

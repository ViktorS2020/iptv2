#!/usr/bin/env bash
set -euo pipefail
URL="${DISCORD_WEBHOOK_URL:-$(cat "$HOME/.config/iptv2/discord_webhook" 2>/dev/null || true)}"
[ -n "$URL" ] || { echo "Задайте DISCORD_WEBHOOK_URL або ~/.config/iptv2/discord_webhook" >&2; exit 1; }
jq -n --arg c "${1:-}" '{content:$c}' | curl -fsS -X POST -H "Content-Type: application/json" -d @- "$URL"
echo

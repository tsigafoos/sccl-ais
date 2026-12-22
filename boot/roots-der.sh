#!/usr/bin/env bash
# Converts a PEM CA bundle (e.g. /etc/ssl/certs/ca-certificates.crt) into concatenated
# DER, the format x509::parse_roots reads (/etc/ais/roots.der in the image).
#   boot/roots-der.sh BUNDLE OUT
set -euo pipefail
[[ $# -eq 2 ]] || { echo "usage: $0 BUNDLE OUT" >&2; exit 2; }
awk '/-----BEGIN CERTIFICATE-----/{b="";next} /-----END CERTIFICATE-----/{print b;next} {gsub(/[ \t\r]/,""); b=b $0}' "$1" |
  while read -r l; do printf '%s' "$l" | base64 -d; done > "$2"
[[ -s $2 ]] || { echo "no certificates in $1" >&2; exit 1; }

#!/usr/bin/env bash
set -eu
exec "${TEST_BINARY:?}" "$@" >>"${PROFILE:?}/app.log" 2>&1

#!/bin/bash
# .github/setup-branch-protection.sh
# Configure branch protection using the GitHub REST API.
#
# Requires a personal access token with repo scope or fine-grained Administration write access.
#
# Usage:
#   GITHUB_TOKEN=<tu_token> bash .github/setup-branch-protection.sh
#
# Alternatively, export GITHUB_TOKEN before running the script.

set -e

OWNER="${OWNER:-}"
REPO="${REPO:-}"

if [[ -z "$OWNER" || -z "$REPO" ]]; then
  REMOTE_URL=$(git config --get remote.origin.url 2>/dev/null || true)
  if [[ "$REMOTE_URL" =~ github.com[:/]([^/]+)/([^/.]+)(\.git)?$ ]]; then
    OWNER="${BASH_REMATCH[1]}"
    REPO="${BASH_REMATCH[2]}"
  fi
fi

if [[ -z "$OWNER" || -z "$REPO" ]]; then
  echo "ERROR: Could not determine OWNER/REPO."
  echo "Set the environment variables and try again:"
  echo "  OWNER=<owner> REPO=<repo> GITHUB_TOKEN=<token> bash .github/setup-branch-protection.sh"
  exit 1
fi

API="https://api.github.com/repos/${OWNER}/${REPO}/branches"

if [[ -z "$GITHUB_TOKEN" ]]; then
    echo "ERROR: GITHUB_TOKEN is not set."
    echo "Export your personal access token before running this script:"
    echo "  export GITHUB_TOKEN=ghp_xxxx..."
    exit 1
fi

AUTH_HEADER="Authorization: Bearer ${GITHUB_TOKEN}"
ACCEPT_HEADER="Accept: application/vnd.github+json"
API_VERSION="X-GitHub-Api-Version: 2022-11-28"

put_protection() {
    local BRANCH="$1"
    local PAYLOAD="$2"
    echo ">> Configuring protection for branch: ${BRANCH}"
    RESPONSE=$(curl -s -o /dev/null -w "%{http_code}" \
        -X PUT \
        -H "$AUTH_HEADER" \
        -H "$ACCEPT_HEADER" \
        -H "$API_VERSION" \
        -H "Content-Type: application/json" \
        -d "$PAYLOAD" \
        "${API}/${BRANCH}/protection")
    if [[ "$RESPONSE" == "200" ]]; then
        echo "   OK (HTTP ${RESPONSE})"
    else
        echo "   ERROR (HTTP ${RESPONSE}) — check token permissions."
        exit 1
    fi
}

# ── main: require pull requests
MAIN_PAYLOAD=$(cat <<'EOF'
{
  "required_status_checks": {
    "strict": true,
    "contexts": ["Tests (l400)"]
  },
  "enforce_admins": false,
  "required_pull_request_reviews": {
    "dismiss_stale_reviews": false,
    "require_code_owner_reviews": false,
    "required_approving_review_count": 0
  },
  "restrictions": null,
  "allow_force_pushes": false,
  "allow_deletions": false,
  "block_creations": false
}
EOF
)
put_protection "main" "$MAIN_PAYLOAD"

# ── testing: require pull requests
TESTING_PAYLOAD=$(cat <<'EOF'
{
  "required_status_checks": {
    "strict": true,
    "contexts": ["Tests (l400)"]
  },
  "enforce_admins": false,
  "required_pull_request_reviews": {
    "dismiss_stale_reviews": false,
    "require_code_owner_reviews": false,
    "required_approving_review_count": 0
  },
  "restrictions": null,
  "allow_force_pushes": false,
  "allow_deletions": false,
  "block_creations": false
}
EOF
)
put_protection "testing" "$TESTING_PAYLOAD"

# ── develop: block force pushes and deletion
DEVELOP_PAYLOAD=$(cat <<'EOF'
{
  "required_status_checks": null,
  "enforce_admins": false,
  "required_pull_request_reviews": null,
  "restrictions": null,
  "allow_force_pushes": false,
  "allow_deletions": false,
  "block_creations": false
}
EOF
)
put_protection "develop" "$DEVELOP_PAYLOAD"

echo ""
echo "=== Branch protection configured ==="
echo "  main    → PR required with a passing 'Tests (l400)' check"
echo "  testing → PR required with a passing 'Tests (l400)' check"
echo "  develop → direct pushes allowed, force pushes blocked"

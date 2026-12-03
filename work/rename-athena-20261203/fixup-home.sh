#!/usr/bin/env bash
# Library: rewrite absolute paths inside a moved home. Usage: fixup_home OLD NEW HOSTNEW HOME_DIR
# Used by 2-rename-as-root.sh (and testable on a fake home).
fixup_home() {
  local OLD=$1 NEW=$2 HOSTNEW=$3 H=$4 f d v l
  # 1) text config files holding absolute paths / the old tailnet name
  for f in "$H/.docker/contexts/meta/"*/meta.json "$H/.dropbox/info.json" "$H/.claude.json" \
           "$H/.claude/plugins/known_marketplaces.json" "$H/.claude/plugins/installed_plugins.json" \
           "$H/.config/Claude/claude_desktop_config.json" "$H/.cargo/config.toml" \
           "$H/.local/share/applications/claude-code-url-handler.desktop" \
           "$H/.local/share/kservices5/ServiceMenus/com.anthropic.Claude.SendTo.desktop" \
           "$H/.local/share/kio/servicemenus/com.anthropic.Claude.SendTo.desktop"; do
    [ -f "$f" ] && [ ! -L "$f" ] && sed -i "s#/home/$OLD#/home/$NEW#g; s#$OLD-proliant-dl360-gen9#$HOSTNEW#g" "$f"
  done
  # 2) Claude Code per-project dirs are named after the path ("/" and non-alnum -> "-")
  if [ -d "$H/.claude/projects" ]; then
    for d in "$H/.claude/projects/-home-$OLD" "$H/.claude/projects/-home-$OLD-"*; do
      [ -d "$d" ] || continue
      local b=${d##*/}; local nb="-home-$NEW${b#-home-$OLD}"
      [ -e "$H/.claude/projects/$nb" ] && { echo "SKIP (exists): $nb"; continue; }
      mv "$d" "$H/.claude/projects/$nb"
    done
  fi
  # 3) absolute symlinks into the old home (bin links, venv python, uv tools, firefox...) — skip big trees
  while IFS= read -r l; do
    ln -sfn "$(readlink "$l" | sed "s#^/home/$OLD#/home/$NEW#")" "$l"
  done < <(find "$H" -xdev \( -path "$H/Dropbox" -o -path "$H/.cache" -o -path "$H/snap" -o -path "$H/.docker/desktop" \) -prune \
             -o -type l -lname "/home/$OLD*" -print 2>/dev/null)
  # 4) venv / uv-tool text files: pyvenv.cfg, shebangs, activate*, RECORD/direct_url (not .pyc, not binaries)
  for v in "$H/.local/share/uv/tools/"* "$H/.local/share/typhoon-ocr-mcp" "$H/python-projects/typhoon-ocr/.venv"; do
    [ -d "$v" ] || continue
    grep -rIl --exclude='*.pyc' -e "/home/$OLD" "$v" 2>/dev/null | while IFS= read -r f; do
      [ -L "$f" ] || sed -i "s#/home/$OLD#/home/$NEW#g" "$f"
    done
  done
  return 0
}

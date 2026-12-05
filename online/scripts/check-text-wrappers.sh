#!/usr/bin/env bash
# User text reaches the screen only through the five wrappers in crates/ob-app/src/text/ (label,
# wrapped, field, markdown_view, markdown_editor), where the right-to-left fixes live. This fails
# when code outside that folder uses a kit or GPUI text component directly.
set -euo pipefail
cd "$(dirname "$0")/.."
pattern='\b(Input::new|Textarea::new|Editor::new|Label::new|StyledText|InteractiveText|TextView|RtlText|gpui_bidi|markdown::Markdown)\b'
hits=$(grep -rnE "$pattern" crates/ob-app/src --include='*.rs' | grep -v '^crates/ob-app/src/text/' || true)
if [ -n "$hits" ]; then
  echo "User text must go through crates/ob-app/src/text/ wrappers. Found direct text components:" >&2
  echo "$hits" >&2
  exit 1
fi
echo "text wrappers: ok"

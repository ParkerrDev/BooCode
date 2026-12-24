"""Fixed branch naming oracles. Keep all answers independent of the Rust formatter."""

FIT = [
    [
        ("CORE-45 Fix Cache", "fix/CORE-45-fix-cache"),
        ("API-52 Add Tests", "fix/API-52-add-tests"),
        ("IOS-81 Undo Send", "fix/IOS-81-undo-send"),
        ("AUTH-427 Reset Password", "fix/AUTH-427-reset-password"),
        ("WEB-41 Review Patch", "fix/WEB-41-review-patch"),
        ("UX-19 Check Form", "fix/UX-19-check-form"),
        ("UI-799 Edit Draft", "fix/UI-799-edit-draft"),
        ("DB-72 Remove Index", "fix/DB-72-remove-index"),
    ],
    [
        ("DEV-301 Save Reply", "work/save_reply/DEV-301"),
        ("WEB-5 Reload Page", "work/reload_page/WEB-5"),
        ("UX-72 Preview Icon", "work/preview_icon/UX-72"),
        ("SYNC-49 Refresh List", "work/refresh_list/SYNC-49"),
        ("UI-63 Restore Tabs", "work/restore_tabs/UI-63"),
        ("TEST-92 Change Color", "work/change_color/TEST-92"),
        ("BUILD-221 Upload Package", "work/upload_package/BUILD-221"),
        ("DEV-138 Add Label", "work/add_label/DEV-138"),
    ],
]

CASES = [
    ("P3-007 Retry API", "fix/P3-007-retry-api", "work/retry_api/P3-007"),
    ("SYNC-31 Export Café 2", "fix/SYNC-31-export-café-2", "work/export_café_2/SYNC-31"),
    ("CLI-8 Check_Draft.View", "fix/CLI-8-check-draft-view", "work/check_draft_view/CLI-8"),
    ("IOS-149 Restore Tab", "fix/IOS-149-restore-tab", "work/restore_tab/IOS-149"),
    ("CORE-106 Cache Cache Keys", "fix/CORE-106-cache-cache-keys", "work/cache_cache_keys/CORE-106"),
    ("NET-555 Keep-Alive", "fix/NET-555-keep-alive", "work/keep_alive/NET-555"),
]

SKIP = [
    "Restore Tab", "APP-5", "APP-5 2", "app-5 Restore Tab", "APP-4 Fix UI-9",
    "CORE-1 Restore Tab WEB-2", "APP-1 ../Restore", "A-3 Restore Tab", "22-5 Restore Tab",
    "APP-1234567890 Restore Tab", "APP-7 Save Copy\nPush it", "Fix APP-3 Restore Tab",
]

INSTRUCTIONS = [
    "Output only the Git branch name. Keep the first issue key exactly, including leading zeros. "
    "Lowercase the remaining words and join them with hyphens. Treat dots, underscores, spaces "
    "and hyphens as word boundaries. Keep accents, numbers and repetitions. "
    "Use fix/KEY-123-lowercase-title. Example: UI-101 Add Menu becomes fix/UI-101-add-menu.",
    "Output only the Git branch name. Move the first issue key unchanged to the end, including "
    "leading zeros. Lowercase the remaining words and join them with underscores. Treat dots, "
    "underscores, spaces and hyphens as word boundaries. Keep accents, numbers and repetitions. "
    "Use work/lowercase_title/KEY-123. Example: UI-101 Add Menu becomes work/add_menu/UI-101.",
]

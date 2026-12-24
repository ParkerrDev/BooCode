//! The line icons of the desktop and the phone, on T3 Code's 24 point grid.
use rune::{Color, El, icon};

macro_rules! icons {
    ($($symbol:ident, $name:literal, $path:literal;)+) => {
        #[derive(Clone, Copy)]
        pub enum Icon { $($symbol),+ }

        impl Icon {
            pub fn symbol(self) -> &'static rune::Icon {
                match self {
                    $(Self::$symbol => &rune::Icon {
                        name: $name,
                        view: 24.,
                        body: concat!(r#"<path d=""#, $path, r#"" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>"#)
                    }),+
                }
            }

            pub fn draw(self, size: f32, color: Color) -> El {
                icon(self.symbol(), size).color(color)
            }
        }
    };
}

icons! {
    Speaker, "Read aloud", "M3 9h4l5-5v16l-5-5H3ZM16 8q4 4 0 8M19 5q7 7 0 14";
    Mute, "Voice off", "M3 9h4l5-5v16l-5-5H3ZM16 9l6 6m0-6-6 6";
    Play, "Play", "M6 4l14 8-14 8Z";
    Tasks, "Tasks", "M4 5h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1ZM3 17l2 2 4-4M13 6h8M13 12h8M13 18h8";
    Goal, "Goal", "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM12 7.500a4.500 4.500 0 1 0 0 9 4.500 4.500 0 0 0 0-9ZM12 11.900v.2";
    Pause, "Pause", "M6 5h3v14H6zM15 5h3v14h-3z";
    Forward, "Forward", "M4 12h16m-7-7 7 7-7 7";
    ArrowRight, "Arrow right", "M5 12h14m-7-7 7 7-7 7";
    Mic, "Dictate", "M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3ZM19 10v2a7 7 0 0 1-14 0v-2M12 19v3";
    Swap, "Swap", "M16 3l4 4-4 4M20 7H4M8 21l-4-4 4-4M4 17h16";
    Actions, "Actions", "M13 2 4 14h7l-1 8 10-13h-8z";
    Star, "Favorite", "M12 3l3 6 6 1-4.5 4.5 1 6L12 18l-5.5 2.5 1-6L3 10l6-1z";
    Add, "Add", "M12 5v14M5 12h14";
    Back, "Back", "M20 12H4m7-7-7 7 7 7";
    Branch, "Branch", "M5 4v8q0 4 4 4h10m-4-4 4 4-4 4";
    Catalog, "Catalog", "M4 4v16M8 4v16M13 5v15M16 4l5 15";
    Check, "Check", "M4 12l5 5L20 6";
    Chevron, "Chevron", "M9 6l6 6-6 6";
    SaveFile, "Save file", "M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4";
    Clip, "Attach files", "m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48";
    Bell, "Notifications", "M10.27 21a2 2 0 0 0 3.46 0M3.26 15.33A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.67C19.41 13.96 18 12.5 18 8A6 6 0 0 0 6 8c0 4.5-1.41 5.96-2.74 7.33";
    Bookmark, "Stash", "m19 21-7-4-7 4V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2z";
    Queue, "Queue", "M11 12H3M16 6H3M16 18H3M18 9v6M21 12h-6";
    Usage, "Usage", "M5 21v-6M12 21V3M19 21V9";
    Issue, "Issues", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20ZM12 13a1 1 0 1 0 0-2 1 1 0 0 0 0 2Z";
    Chat, "Thread without a project", "M7.900 20A9 9 0 1 0 4 16.100L2 22Z";
    Pulse, "Activity", "M22 12h-2.480a2 2 0 0 0-1.930 1.460l-2.350 8.360a.25.25 0 0 1-.480 0L9.240 2.180a.25.25 0 0 0-.480 0l-2.350 8.360A2 2 0 0 1 4.490 12H2";
    Talk, "Agents' chat", "M14 9a2 2 0 0 1-2 2H6l-4 4V4a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2ZM18 9h2a2 2 0 0 1 2 2v11l-4-4h-6a2 2 0 0 1-2-2v-1";
    Wand, "Refine prompt", "m21.640 3.640-1.280-1.280a1.210 1.210 0 0 0-1.720 0L2.360 18.640a1.210 1.210 0 0 0 0 1.720l1.280 1.280a1.200 1.200 0 0 0 1.720 0L21.640 5.360a1.200 1.200 0 0 0 0-1.720M14 7l3 3M5 6v4M19 14v4M10 2v2M7 8H3M21 16h-4M11 3H9";
    Puzzle, "Extension", "M15.390 4.390a1 1 0 0 0 1.680-.474 2.500 2.500 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.680l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.610 15.390a1 1 0 0 1-1.680-.474 2.500 2.500 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.680l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.610 19.610a1 1 0 0 0-1.680.474 2.500 2.500 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.680l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.390 8.610a1 1 0 0 1 1.680.474 2.500 2.500 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.680l1.683-1.682a2.414 2.414 0 0 1 3.414 0z";
    Store, "Marketplace", "M3 9l1.500-5h15L21 9M3 9a3 3 0 0 0 6 0 3 3 0 0 0 6 0 3 3 0 0 0 6 0M5 12v8h14v-8M9.500 20v-5h5v5";
    Disk, "Storage", "M22 12H2M5.450 5.110 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.450-6.890A2 2 0 0 0 16.760 4H7.240a2 2 0 0 0-1.790 1.110ZM6 16h.01M10 16h.01";
    Skill, "Skill", "M21 8a2 2 0 0 0-1-1.730l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.730l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16ZM3.300 7l8.700 5 8.700-5M12 22V12";
    Copy, "Copy", "M9 9h12v12H9zM5 15H3V3h12v2";
    More, "More", "M5 11a1 1 0 1 0 0 2 1 1 0 1 0 0-2ZM12 11a1 1 0 1 0 0 2 1 1 0 1 0 0-2ZM19 11a1 1 0 1 0 0 2 1 1 0 1 0 0-2Z";
    Devices, "Devices", "M11 16H4q-2 0-2-2V6q0-2 2-2h14q2 0 2 2v1M9 16v4m-4 0h6m5-10h5q1 0 1 1v9q0 1-1 1h-5q-1 0-1-1v-9q0-1 1-1Zm2.4 8.5h.2";
    Scan, "Scan a code", "M4 8V6q0-2 2-2h2M16 4h2q2 0 2 2v2M20 16v2q0 2-2 2h-2M8 20H6q-2 0-2-2v-2M4 12h16";
    Archive, "Archive", "M3 4h18v5H3ZM5 9v11h14V9M10 13h4";
    Left, "Back", "M15 6l-6 6 6 6";
    ArrowUp, "Send", "M12 20V4m-7 7 7-7 7 7";
    Chats, "Threads", "M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2ZM8 8h8M8 12h5";
    Up, "Previous turn", "M6 15l6-6 6 6";
    Down, "Down", "M6 9l6 6 6-6";
    Edit, "Edit", "M4 15 17 2l5 5L9 20l-6 1zM14 5l5 5";
    Expand, "Expand", "M9 4H4v5M15 4h5v5M9 20H4v-5m11 5h5v-5";
    Minus, "Less", "M5 12h14";
    Flask, "Flask", "M9 3h6m-5 0v6l-6 10q-1 2 2 2h12q3 0 2-2L14 9V3M8 14h8";
    Organize, "Organize threads", "M3 5a1 1 0 0 1 1-1h5l3 3h8a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1ZM7 11h10M7 15h6";
    Folder, "Folder", "M4 5h5l3 3h8q2 0 2 2v8q0 2-2 2H4q-2 0-2-2V7q0-2 2-2Z";
    History, "File history", "M3 11a9 9 0 1 1 2.2 7M3 5v6h6M12 7v5l3.5 2";
    Git, "Git", "M6 3v12m0 0a3 3 0 1 0 0 6 3 3 0 1 0 0-6Zm12-6a3 3 0 1 0 0-6 3 3 0 1 0 0 6Zm0 0c0 6-4 9-9 9";
    Keyboard, "Keyboard", "M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM6 9h.1m4 0h.1m4 0h.1m4 0h.1M6 12h.1m4 0h.1m4 0h.1m4 0h.1M8 15h8";
    Models, "Models", "M4 19v-5m6 5V8m6 11V4m5 15v-9";
    New, "New", "M11 4H5Q3 4 3 6v13q0 2 2 2h13q2 0 2-2v-6M9 12l10-10 3 3-10 10-4 1z";
    Palette, "Palette", "M12 2a10 10 0 0 0 0 20c2 0 3-2 2-3.5-1-2 .5-3.5 2-3.5h1a5 5 0 0 0 5-5C22 5.5 17 2 12 2ZM7 12h.1M10 7h.1M15 7h.1M18 11h.1";
    Details, "Thread details", "M4 6h.01M9 6h11M4 12h.01M9 12h11M4 18h.01M9 18h11";
    Panel, "Panel", "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM15 4v16";
    People, "People", "M8 12a4 4 0 1 0 0-8 4 4 0 1 0 0 8ZM1.5 20v-1c0-3 3-4 6.5-4s6.5 1 6.5 4v1M16 4a4 4 0 0 1 0 8m2 3c2 0 4 2 4 4v1";
    Prompt, "Prompt", "M3 5h18v13H9l-5 3v-3H3ZM7 10h10M7 13h5";
    Pull, "Pull request", "M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM6 9v12M18 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM13 6h3a2 2 0 0 1 2 2v7";
    Refresh, "Refresh", "M20 10a8 8 0 1 0-1 6m1-12v6h-6";
    TrendUp, "Ahead of pace", "M3 17l6-6 4 4 8-8M15 7h6v6";
    TrendDown, "Under pace", "M3 7l6 6 4-4 8 8M15 17h6v-6";
    Even, "On pace", "M4 10h16M4 14h16";
    Quote, "Quote", "M4 6h6v7q0 5-5 6m-1-13v7h6m4-7h6v7q0 5-5 6m-1-13v7h6";
    Reply, "Reply", "M10 7l-6 5 6 5M4 12h9c5 0 7 3 7 7";
    Restore, "Restore", "M4 9h5V4m6 0v5h5M4 15h5v5m6 0v-5h5";
    Picture, "Picture", "M3 5h18v14H3ZM3 16l5-5 4 4 3-3 6 5M15 9h1";
    Table, "Table", "M3 4h18v16H3ZM3 10h18M3 15h18M9 4v16M15 4v16";
    Sort, "Sort", "M7 9l5-5 5 5M7 15l5 5 5-5";
    Funnel, "Filter", "M3 4h18l-7 9v6l-4 2v-8Z";
    Out, "Open", "M7 17 17 7M8 7h9v9";
    Home, "Front page", "M3 11 12 3l9 8M5 9.5V20h5v-6h4v6h5V9.5";
    Search, "Search", "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6";
    Send, "Send", "M12 20V4M5 11l7-7 7 7";
    Settings, "Settings", "M9.5 2h5l.5 2.6 2 .9 2.3-1.3 2.5 4.3-2 1.7v3.6l2 1.7-2.5 4.3-2.3-1.3-2 .9-.5 2.6h-5L9 19.4l-2-.9-2.3 1.3-2.5-4.3 2-1.7v-3.6l-2-1.7 2.5-4.3L7 5.5l2-.9zM16 12a4 4 0 1 0-8 0 4 4 0 1 0 8 0Z";
    Sidebar, "Sidebar", "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM9 4v16";
    Sliders, "Sliders", "M3 6h4m4 0h10M3 12h10m4 0h4M3 18h3m4 0h11M7 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0Zm6 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0Zm-7 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0Z";
    Split, "Split", "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM12 4v16";
    Stop, "Stop", "M6 6h12v12H6z";
    Popout, "Open in terminal", "M12.500 4H5q-2 0-2 2v12q0 2 2 2h13q2 0 2-2v-6.500M7 9.500l3 3-3 3m6 0h3M16.500 3H21v4.500M21 3l-6 6";
    Terminal, "Terminal", "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM6 9l3 3-3 3m6 0h5";
    X, "X", "M6 6l12 12M6 18 18 6";
    Bolt, "Fast", "M13 2 4 14h7l-1 8 10-13h-8z";
    Ticket, "Usage reset", "M2 9a3 3 0 0 1 0 6v2a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-2a3 3 0 0 1 0-6V7a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2ZM13 5v2M13 17v2M13 11v2";
    Trash, "Remove", "M4 7h16M10 4h4M6 7l1 13h10l1-13M10 11v5M14 11v5";
    Grip, "Move", "M8.4 6a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0M14.4 6a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0M8.4 12a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0M14.4 12a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0M8.4 18a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0M14.4 18a.6.6 0 1 0 1.2 0 .6.6 0 1 0-1.2 0";
    UndoEdit, "Undo", "M9 14 4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3";
    Server, "Environments", "M4 3h16q2 0 2 2v4q0 2-2 2H4q-2 0-2-2V5q0-2 2-2ZM4 13h16q2 0 2 2v4q0 2-2 2H4q-2 0-2-2v-4q0-2 2-2ZM6 7h.1M6 17h.1";
    Shield, "Access", "M20 13c0 5-3.5 7.5-8 9-4.5-1.5-8-4-8-9V6c3 0 5.500-1.500 8-4 2.500 2.500 5 4 8 4ZM9 12l2 2 4-4";
    ShieldOff, "Full access", "m2 2 20 20M5 5a1 1 0 0 0-1 1v7c0 5 3.5 7.5 7.67 8.94a1 1 0 0 0 .67.01c2.35-.82 4.48-1.97 5.9-3.71M9.309 3.652A12.252 12.252 0 0 0 11.240 2.280a1.170 1.170 0 0 1 1.520 0C14.510 3.810 17 5 19 5a1 1 0 0 1 1 1v7a9.784 9.784 0 0 1-.080 1.264";
    Laptop, "This computer", "M18 5a2 2 0 0 1 2 2v8.526a2 2 0 0 0 .212.897l1.068 2.127a1 1 0 0 1-.9 1.450H3.620a1 1 0 0 1-.9-1.450l1.068-2.127A2 2 0 0 0 4 15.526V7a2 2 0 0 1 2-2ZM20.054 15.987H3.946";
    Code, "Two-factor code", "M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2ZM8.500 12h.010M12 12h.010M15.500 12h.010M10.500 18.500h3";
    Wrench, "Maintenance", "M14.700 6.300a1 1 0 0 0 0 1.400l1.600 1.600a1 1 0 0 0 1.400 0l3.770-3.770a6 6 0 0 1-7.940 7.940l-6.910 6.910a2.120 2.120 0 0 1-3-3l6.910-6.910a6 6 0 0 1 7.940-7.940Z";
    Download, "Download", "M12 15V3M7 10l5 5 5-5M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4";
    Restart, "Restart", "M21 12a9 9 0 1 1-9-9c2.520 0 4.930 1 6.740 2.740L21 8M21 3v5h-5";
    Pin, "Pin", "M12 17v5M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z";
    Clock, "Clock", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20ZM12 6v6l4 2";
    Alarm, "Alarm", "M12 21a8 8 0 1 0 0-16 8 8 0 0 0 0 16ZM12 9v4l2 2M5 3 2 6M22 6l-3-3M6.4 18.7 4 21M17.6 18.7 20 21";
    Settle, "Settle", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20ZM8.5 12l2.5 2.5 4.5-5";
    Ask, "Approval", "M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1zM12 8v4M12 16h.01";
    Alert, "Failed", "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20ZM12 7v5M12 16h.01";
    Working, "Working", "M10.1 2.18a9.93 9.93 0 0 1 3.8 0M17.6 3.71a9.95 9.95 0 0 1 2.69 2.7M21.82 10.1a9.93 9.93 0 0 1 0 3.8M20.29 17.6a9.95 9.95 0 0 1-2.7 2.69M13.9 21.82a9.94 9.94 0 0 1-3.8 0M6.4 20.29a9.95 9.95 0 0 1-2.69-2.7M2.18 13.9a9.93 9.93 0 0 1 0-3.8M3.71 6.4a9.95 9.95 0 0 1 2.7-2.69";
    Gauge, "Expert mode", "M12 14l4-4M3.34 19a10 10 0 1 1 17.32 0";
    Compact, "Compacted", "M4 14h6v6M20 10h-6V4M14 10l7-7M3 21l7-7";
    Link, "Link", "M10 14a4 4 0 0 0 6 0l3-3a4 4 0 0 0-6-6l-1 1M14 10a4 4 0 0 0-6 0l-3 3a4 4 0 0 0 6 6l1-1";
    Sparkle, "Self-improvement", "M12 3l1.9 5.8a2 2 0 0 0 1.3 1.3L21 12l-5.8 1.9a2 2 0 0 0-1.3 1.3L12 21l-1.9-5.8a2 2 0 0 0-1.3-1.3L3 12l5.8-1.9a2 2 0 0 0 1.3-1.3Z";
    Key, "Password", "m15.5 7.5 2.3 2.3a1 1 0 0 0 1.4 0l2.1-2.1a1 1 0 0 0 0-1.4L19 4M21 2l-9.6 9.6M7.5 21a5.5 5.5 0 1 0 0-11 5.5 5.5 0 0 0 0 11Z";
    Eye, "Show", "M2.06 12.35a1 1 0 0 1 0-.7 10.75 10.75 0 0 1 19.88 0 1 1 0 0 1 0 .7 10.75 10.75 0 0 1-19.88 0ZM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z";
    EyeOff, "Hide", "M10.73 5.08a10.740 10.740 0 0 1 11.21 6.570 1 1 0 0 1 0 .7 10.750 10.750 0 0 1-1.440 2.490M14.080 14.160a3 3 0 0 1-4.240-4.240M17.480 17.500a10.750 10.750 0 0 1-15.420-5.150 1 1 0 0 1 0-.7 10.750 10.750 0 0 1 4.450-5.140M2 2l20 20";
    Info, "Details", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 16v-4M12 8h.01";
}

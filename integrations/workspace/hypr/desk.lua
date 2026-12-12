-- An agent's desk: a Hyprland of its own, running as one window on the
-- agents' workspace. Its windows live on AGENT, a headless output of this
-- instance only, which keeps drawing while you look elsewhere, so the agent
-- can take screenshots and click there at any time. The window you see
-- mirrors AGENT. Nothing here touches your own session's outputs.
hl.config({
  general = { gaps_in = 4, gaps_out = 8, border_size = 2 },
  decoration = { rounding = 0, blur = { enabled = false }, shadow = { enabled = false } },
  animations = { enabled = false },
  misc = {
    disable_hyprland_logo = true,
    disable_splash_rendering = true,
    background_color = 0xff1e1e2e,
    focus_on_activate = true,
  },
  ecosystem = { no_update_news = true, no_donation_nag = true },
})

hl.monitor({ output = "AGENT", mode = "1600x1000@30", position = "0x0", scale = 1 })
hl.monitor({ output = "WAYLAND-1", mode = "preferred", position = "auto", scale = 1, mirror = "AGENT" })

for i = 1, 9 do
  hl.workspace_rule({ workspace = tostring(i), monitor = "AGENT", default = i == 1 })
end

-- AGENT is made after start, then a reload lets the mirror and the
-- workspace rules see it.
hl.on("hyprland.start", function()
  hl.exec_cmd("hyprctl output create headless AGENT && sleep 0.3 && hyprctl reload && hyprctl dispatch 'hl.dsp.focus({ monitor = \"AGENT\" })'")
end)

# Ticket workspaces

Add these entries under `keybindings` in your GlazeWM YAML configuration:

```yaml
  # Move the current window to the lowest empty number and follow it.
  - commands: ['move --lowest-empty-workspace']
    bindings: ['alt+shift+n']

  # Open the lowest empty numbered workspace before launching ticket apps.
  - commands: ['focus --lowest-empty-workspace']
    bindings: ['alt+n']

  # Exchange this ticket's windows and layout with number minus one.
  - commands: ['swap-workspace-previous']
    bindings: ['alt+shift+page_up']

  # Arrange exactly four tiled windows into equal quarters.
  - commands: ['set-grid-layout']
    bindings: ['alt+shift+g']

  # Named workspaces are selected explicitly.
  - commands: ['focus --workspace reference']
    bindings: ['alt+r']
  - commands: ['focus --workspace inbox']
    bindings: ['alt+i']
```

Configure the numbered workspaces and named workspaces you want to use:

```yaml
workspaces:
  - name: '1'
  - name: '2'
  - name: '3'
  - name: '4'
  - name: '5'
  - name: '6'
  - name: 'inbox'
  - name: 'reference'
```

Number selection starts at 1, uses numeric order regardless of config order,
and excludes the current workspace. Only canonical positive integer names
(`1`, `2`, etc.) count; names such as `01`, `0`, and `reference` do not.
A workspace is empty only when it has no managed windows, including floating,
fullscreen, and minimized windows, on any monitor. Inactive configured
workspaces are eligible and activated as needed. If all numbered workspaces
are occupied, the command reports an error; add more numbers to the config.
These commands do not allocate unconfigured workspace numbers.

Swapping workspace 6 with 5 exchanges their complete window trees, proportions,
and focus history, including floating windows. Focus follows the current ticket.
Workspace names, display names, monitor bindings, and keep-alive settings stay
with their numbered slots. Cross-monitor swaps adjust floating placement and
DPI. Swapping workspace 1 does nothing. Named workspaces and missing preceding
numbers produce an error. Swaps are runtime layout changes, not config edits.

Grid layout requires exactly four tiled windows. It preserves focus, orders
the existing tiled windows down the left column then down the right column,
and leaves non-tiled windows alone. It is an on-demand layout; subsequent window
creation and closing use GlazeWM's usual split behavior.

Build and verify with `cargo test -p wm -p wm-common` and `cargo build`.
Run the custom build after stopping the installed WM; these commands require
the modified binary. The existing installed GlazeWM will not recognize them.

use anyhow::Context;
use wm_common::{GapsConfig, TilingDirection, WmEvent, WorkspaceConfig};

use super::activate_workspace;
use crate::{
  commands::container::{
    flatten_split_container, set_focused_descendant,
    wrap_in_split_container,
  },
  models::{SplitContainer, Workspace},
  traits::{
    CommonGetters, PositionGetters, TilingDirectionGetters,
    TilingSizeGetters, WindowGetters,
  },
  user_config::UserConfig,
  wm_state::WmState,
};

/// Parses a canonical positive workspace number, excluding names and
/// aliases.
fn workspace_number(name: &str) -> Option<u64> {
  let number = name.parse::<u64>().ok()?;
  (number > 0 && number.to_string() == name).then_some(number)
}

/// Selects numerically rather than by config order, excluding the origin.
fn lowest_empty_name<'a>(
  names: impl Iterator<Item = &'a str>,
  occupied: impl Fn(&str) -> bool,
  origin: &str,
) -> Option<String> {
  names
    .filter(|name| *name != origin && !occupied(name))
    .filter_map(|name| workspace_number(name).map(|number| (number, name)))
    .min_by_key(|(number, _)| *number)
    .map(|(_, name)| name.to_string())
}

/// Finds the lowest empty configured numbered workspace across all
/// monitors.
pub fn lowest_empty_workspace_name(
  workspaces: &[Workspace],
  configs: &[WorkspaceConfig],
  origin: &str,
) -> Option<String> {
  lowest_empty_name(
    configs.iter().map(|config| config.name.as_str()),
    |name| {
      workspaces.iter().any(|workspace| {
        workspace.config().name == name
          && workspace
            .descendants()
            .any(|child| child.as_window_container().is_ok())
      })
    },
    origin,
  )
}

/// Arranges four tiled windows in two equal columns with two equal rows
/// each. Floating, minimized, and fullscreen windows retain their state.
pub fn set_grid_layout(
  workspace: &Workspace,
  state: &mut WmState,
  config: &UserConfig,
) -> anyhow::Result<()> {
  arrange_grid(workspace, &config.value.gaps)?;
  state
    .pending_sync
    .queue_container_to_redraw(workspace.clone());
  state.emit_event(WmEvent::TilingDirectionChanged {
    direction_container: workspace.to_dto()?,
    new_tiling_direction: TilingDirection::Horizontal,
  });
  Ok(())
}

/// Builds the grid tree while preserving window identity and focus
/// history.
fn arrange_grid(
  workspace: &Workspace,
  gaps: &GapsConfig,
) -> anyhow::Result<()> {
  let windows = workspace
    .descendants()
    .filter(|child| child.is_tiling_window())
    .collect::<Vec<_>>();
  anyhow::ensure!(
    windows.len() == 4,
    "Grid layout requires exactly four tiled windows."
  );

  // Flatten from the leaves upwards to preserve the existing window order.
  let splits = workspace
    .descendants()
    .filter_map(|child| child.as_split().cloned())
    .collect::<Vec<_>>();
  for split in splits.into_iter().rev() {
    flatten_split_container(split)?;
  }
  let windows = workspace.tiling_children().collect::<Vec<_>>();
  workspace.set_tiling_direction(TilingDirection::Horizontal);
  for window in &windows {
    window.set_tiling_size(0.25);
  }
  for column in windows.chunks_exact(2) {
    let split =
      SplitContainer::new(TilingDirection::Vertical, gaps.clone());
    wrap_in_split_container(&split, &workspace.clone().into(), column)?;
  }
  Ok(())
}

/// Exchanges complete layout trees without changing workspace slot
/// settings.
fn swap_contents(first: &Workspace, second: &Workspace) {
  std::mem::swap(
    &mut *first.borrow_children_mut(),
    &mut *second.borrow_children_mut(),
  );
  std::mem::swap(
    &mut *first.borrow_child_focus_order_mut(),
    &mut *second.borrow_child_focus_order_mut(),
  );
  let direction = first.tiling_direction();
  first.set_tiling_direction(second.tiling_direction());
  second.set_tiling_direction(direction);
  for workspace in [first, second] {
    for child in workspace.children() {
      *child.borrow_parent_mut() = Some(workspace.clone().into());
    }
  }
}

/// Swaps a numbered ticket with number minus one and follows its focused
/// window. Workspace 1 is a no-op; named or unconfigured targets report an
/// error.
pub fn swap_workspace_previous(
  workspace: &Workspace,
  state: &mut WmState,
  config: &UserConfig,
) -> anyhow::Result<()> {
  let number = workspace_number(&workspace.config().name)
    .context("Only numbered workspaces can be swapped by number.")?;
  if number == 1 {
    return Ok(());
  }
  let target_name = (number - 1).to_string();
  anyhow::ensure!(
    config
      .value
      .workspaces
      .iter()
      .any(|item| item.name == target_name),
    "The preceding numbered workspace is not configured."
  );
  let origin_monitor =
    workspace.monitor().context("No origin monitor.")?;
  let focus = workspace.descendant_focus_order().next();
  if state.workspace_by_name(&target_name).is_none() {
    activate_workspace(Some(&target_name), None, state, config)?;
  }
  let target = state
    .workspace_by_name(&target_name)
    .context("No target workspace.")?;
  let target_monitor = target.monitor().context("No target monitor.")?;
  let previously_displayed = target_monitor.displayed_workspace();
  // Resolve fallible geometry before changing either tree.
  let target_rect = target.to_rect()?;
  let origin_rect = workspace.to_rect()?;
  swap_contents(workspace, &target);
  for (destination, rect) in
    [(workspace, origin_rect), (&target, target_rect)]
  {
    for window in destination
      .descendants()
      .filter_map(|child| child.as_window_container().ok())
    {
      // Stored insertion targets can refer to the old workspace's split
      // tree.
      if let crate::models::WindowContainer::NonTilingWindow(window) =
        &window
      {
        window.set_insertion_target(None);
      }
      if origin_monitor.id() != target_monitor.id() {
        window.set_has_pending_dpi_adjustment(true);
        window.set_floating_placement(
          window.floating_placement().translate_to_center(&rect),
        );
      }
    }
  }
  set_focused_descendant(
    &focus.unwrap_or_else(|| target.clone().into()),
    None,
  );
  state
    .pending_sync
    .queue_focus_change()
    .queue_cursor_jump()
    .queue_container_to_redraw(workspace.clone())
    .queue_container_to_redraw(target.clone())
    .queue_workspace_to_reorder(workspace.clone())
    .queue_workspace_to_reorder(target.clone());
  if let Some(displayed) = previously_displayed {
    state.pending_sync.queue_container_to_redraw(displayed);
  }
  for updated in [workspace, &target] {
    state.emit_event(WmEvent::WorkspaceUpdated {
      updated_workspace: updated.to_dto()?,
    });
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::models::{NonTilingWindow, TilingWindow};

  #[test]
  fn grid_has_equal_quarters_preserves_focus_and_is_repeatable() {
    let windows = (0..4)
      .map(|_| TilingWindow::mock().call())
      .collect::<Vec<_>>();
    let nested = SplitContainer::mock()
      .tiling_direction(TilingDirection::Vertical)
      .tiling_containers(
        windows[1..].iter().cloned().map(Into::into).collect(),
      )
      .call();
    let floating = NonTilingWindow::mock().call();
    let workspace = Workspace::mock()
      .tiling_containers(vec![windows[0].clone().into(), nested.into()])
      .non_tiling_windows(vec![floating.clone()])
      .call();
    set_focused_descendant(&windows[2].clone().into(), None);
    for _ in 0..2 {
      arrange_grid(&workspace, &GapsConfig::default())
        .expect("Build grid.");
      assert_eq!(
        workspace.tiling_direction(),
        TilingDirection::Horizontal
      );
      let columns = workspace.tiling_children().collect::<Vec<_>>();
      assert_eq!(columns.len(), 2);
      for (index, column) in columns.iter().enumerate() {
        let split =
          column.as_direction_container().expect("Column split.");
        assert_eq!(split.tiling_direction(), TilingDirection::Vertical);
        assert_eq!(column.tiling_size(), 0.5);
        let rows = column.tiling_children().collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        for (row, window) in rows.iter().enumerate() {
          assert_eq!(window.id(), windows[index * 2 + row].id());
          assert_eq!(window.tiling_size(), 0.5);
        }
      }
      assert_eq!(
        workspace
          .descendant_focus_order()
          .next()
          .expect("Focus.")
          .id(),
        windows[2].id()
      );
      assert_eq!(
        floating.parent().expect("Floating parent.").id(),
        workspace.id()
      );
    }
  }

  #[test]
  fn invalid_grid_count_does_not_mutate_layout() {
    let window = TilingWindow::mock().call();
    let workspace = Workspace::mock()
      .tiling_direction(TilingDirection::Vertical)
      .tiling_containers(vec![window.clone().into()])
      .call();
    assert!(arrange_grid(&workspace, &GapsConfig::default()).is_err());
    assert_eq!(workspace.children()[0].id(), window.id());
    assert_eq!(workspace.tiling_direction(), TilingDirection::Vertical);
  }

  #[test]
  fn floating_and_minimized_windows_occupy_numbered_workspaces() {
    let occupied = Workspace::mock()
      .name("1".into())
      .non_tiling_windows(vec![NonTilingWindow::mock().call()])
      .call();
    let minimized = Workspace::mock()
      .name("2".into())
      .non_tiling_windows(vec![NonTilingWindow::mock()
        .state(wm_common::WindowState::Minimized)
        .call()])
      .call();
    let empty = workspace("3", TilingDirection::Horizontal);
    let configs = [occupied.config(), minimized.config(), empty.config()];
    assert_eq!(
      lowest_empty_workspace_name(&[occupied, minimized], &configs, "4"),
      Some("3".into())
    );
  }

  #[test]
  fn selects_lowest_number_and_excludes_named_and_occupied_workspaces() {
    let names = ["reference", "10", "3", "1", "2"];
    assert_eq!(
      lowest_empty_name(names.into_iter(), |name| name == "1", "3"),
      Some("2".into())
    );
    assert_eq!(
      lowest_empty_name(["10", "2"].into_iter(), |_| false, "1"),
      Some("2".into())
    );
  }

  #[test]
  fn exhausted_workspaces_and_noncanonical_numbers_are_excluded() {
    assert_eq!(
      lowest_empty_name(["1", "2"].into_iter(), |_| true, "1"),
      None
    );
    for name in ["0", "01", "-1", "+1", "chat", "18446744073709551616"] {
      assert_eq!(workspace_number(name), None);
    }
    assert_eq!(workspace_number("6"), Some(6));
  }

  /// Creates a workspace for tree-only tests without native window
  /// handles.
  fn workspace(name: &str, direction: TilingDirection) -> Workspace {
    Workspace::new(
      WorkspaceConfig {
        name: name.into(),
        display_name: None,
        bind_to_monitor: None,
        keep_alive: false,
      },
      Default::default(),
      direction,
    )
  }

  #[test]
  fn swap_preserves_tree_identity_focus_order_sizes_and_slot_names() {
    use crate::commands::container::attach_container;
    let first = workspace("6", TilingDirection::Horizontal);
    let second = workspace("5", TilingDirection::Vertical);
    let layout =
      SplitContainer::new(TilingDirection::Vertical, Default::default());
    attach_container(&layout.clone().into(), &first.clone().into(), None)
      .expect("Attach test layout.");
    layout.set_tiling_size(0.7);
    let original_focus = first.borrow_child_focus_order().clone();
    swap_contents(&first, &second);
    assert!(!first.has_children());
    assert_eq!(second.children()[0].id(), layout.id());
    assert_eq!(layout.parent().expect("Parent.").id(), second.id());
    assert_eq!(*second.borrow_child_focus_order(), original_focus);
    assert_eq!(layout.tiling_size(), 0.7);
    assert_eq!(second.tiling_direction(), TilingDirection::Horizontal);
    assert_eq!(first.config().name, "6");
    assert_eq!(second.config().name, "5");
    swap_contents(&first, &second);
    assert_eq!(first.children()[0].id(), layout.id());
    assert_eq!(layout.parent().expect("Parent.").id(), first.id());
  }
}

# Files and folders

[中文](files.md) · English

This document describes how Antheia manages folders, saves new files and moves files. Each rule lists the tests that check it.

## Associated folders

Opening a folder associates it with Antheia: it appears under "Folders" in the sidebar and stays there after a restart. Folders that older versions "pinned" become associated folders on upgrade.

"Remove association" only takes the folder out of the sidebar. Nothing on disk is deleted or moved.

Each associated folder remembers how you left it: the files open inside it, the one you were looking at, and the collapsed directories. They come back when you associate it again or start the app. A window opened with "New window" lists the folders but does not reopen files.

A single file can be opened and edited from anywhere; it goes to "Recent" only, not into the tree. When the current file sits in a folder that is not associated, the top of the "Folders" page shows a quiet "Associate this folder" row that associates it in one click.

Tests: `pinned_folders_migrate_into_associated`, `folder_state_records_tabs_active_and_folded_per_root`, `folder_states_are_capped_keeping_associated_ones`

## Sidebar

The sidebar has three pages at the top: "Outline · Folders · Recent".

- **Folders** lists only associated folders, one collapsible group each. Hovering a group header shows "…"; open it (or right-click the header) to refresh, show it in the file manager, or remove the association.
- **Recent** lists recently opened files. The filter box at the top searches recent files and associated folders together, pinyin initials included.

"Associated folders" under General in Settings adds folders or removes associations.

Tests: `recent_reloads_only_when_list_or_stale_changes`, `rank_cache_tracks_query_and_recent_changes`

## Saving a new file

The first Ctrl+S on a new document opens the save dialog; nothing is saved silently. The dialog starts in, in order:

1. the associated folder the sidebar's "Folders" page is in (the group you last clicked, or the only one);
2. the folder you last saved a new file to;
3. "New file location" under General in Settings, by default `Antheia` inside the system Documents folder, created the first time it is needed.

The file name comes from the first heading, with Markdown marks and characters that file names cannot hold removed and long names cut short. Without a heading it is "未命名" (Untitled).

Tests: `save_dir_prefers_sidebar_then_last_then_setting`, `file_name_comes_from_first_heading_sanitized`

## Rename, move and save as

Clicking the file name in the title bar opens a small menu: Rename, Move to…, Save as…, and Show in Explorer (Finder on macOS, the file manager on Linux). The same actions are in the command palette; Rename also has F2, and Save as keeps Ctrl+Shift+S. The right-click menu of sidebar files has "Move to…" too.

- **Rename** turns the name in the title bar into a text box: Enter confirms, Esc cancels.
- **Move to…** lists associated folders first for a one-click move; "Other location…" opens the system folder picker. On the sidebar's "Folders" page, dragging a file onto another folder (a group header or a subfolder) moves it as well.
- After a move or rename, open tabs, version history, file watching and the recent list follow the new path.
- An existing file is never overwritten: renaming says so, and moving first asks whether to "Keep both" (the new name gets 2, 3… appended).

Tests: `move_refuses_to_overwrite_existing_file`, `rename_refuses_to_overwrite_existing_file`

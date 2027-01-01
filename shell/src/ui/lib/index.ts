// The component library: one Solid drawing per `ui-*` component of the plugin contract
// (packages/plugin/src/components.ts), used by the shell's own screens and, through the remote
// bridge (ui/plugins/Remote*.tsx), by plugin views. The shell draws no control of its own: a
// raw <button>, <input>, <select>, <textarea> or <dialog> outside this folder is a lint error.

export { Button, ButtonLink, IconButton, type ButtonLinkProps, type ButtonProps, type IconButtonProps } from "./Button";
export { Dialog, DialogFooter, Tooltip, TOOLTIP_DELAY_MS, type DialogProps } from "./Dialog";
export { Checkbox, ClearSearchButton, Segmented, Select, SwitchControl, TextArea, TextField, type Choice } from "./fields";
export { Glyph, LucideIcon, iconFor } from "./Icon";
export { Badge, Chip, Code, Divider, Heading, Row, Spinner, Stack, Text, type HeadingLevel } from "./layout";
export { Avatar, Empty, Grid, GridCell, Panel, Progress, Scroll, Table, TableCell, TableGrip, TableRow, TableSpanCell, type TableReorder } from "./display";
export { RowGrip } from "./RowGrip";
export { Card, FileIcon, Findings, Kv, KvItem, Stat } from "./data/DataDisplay";
export { Chart } from "./charts/Chart";
export { Legend, type LegendEntry } from "./charts/Legend";
export { Link } from "./Link";
export { pickFiles } from "./pickFiles";
export { CodeBlock, CopyButton, type CodeBlockProps, type CopyButtonProps } from "./copy/Copy";
export { Markdown, type MarkdownLink, type MarkdownProps } from "./Markdown";
export { Menu, MenuDivider, MenuItem, Popover, type CloseReason } from "./Menu";
export { MenuEntries, SubmenuPanel } from "./MenuEntries";
export { MenuGroup, MenuHeading } from "./MenuGroup";
export { SEPARATOR, contextMenu, type MenuAction, type MenuEntry, type MenuFacts, type MenuProvider, type MenuSubmenu } from "./contextMenu";
export { Tabs, type TabItem, type TabMenuRequest } from "./Tabs";
export { isMenuKey } from "./menuKey";
export { RadioGroup, ChoiceText, type FullChoice, type RadioGroupProps } from "./RadioGroup";
export { Listbox, type ListboxProps } from "./Listbox";
export { Suggestions, type SuggestionItem, type SuggestionsProps } from "./Suggestions";
export { suggestionId, suggestionKey, type SuggestionKeyAction } from "./suggestionKeys";
export { Breadcrumb, type BreadcrumbProps } from "./nav/Breadcrumb";
export { Toolbar, type ToolbarProps } from "./nav/Toolbar";
export { PageHeader, PageToolbar, type PageHeaderProps, type PageToolbarProps } from "./nav/PageHeader";
export { SplitButton, type SplitButtonProps } from "./nav/SplitButton";
export { Picker, type PickerProps } from "./nav/Picker";
export { Blame, type BlameProps } from "./git/Blame";
export { CommitList, type CommitListProps } from "./git/CommitList";
export { Conflict, type ConflictProps } from "./git/Conflict";
export { Slider, type SliderProps } from "./Slider";
export { SelectList, type ActivateVia, type SelectListProps, type SelectListRow } from "./SelectList";
export { SortMenu, type SortMenuProps } from "./SelectListBar";
export { applyMove, type ReorderTarget, type SortDirection, type SortOption, type SortState } from "./listOrder";
export { Rail, RAIL_BADGE_MAX, type RailEntry, type RailProps } from "./Rail";
export { SplitView, Splitter, type SplitShare, type SplitterProps } from "./Splitter";
export { KeptScopeContext, useKept, type KeptElementScope } from "./useKept";
export { FileDialog, type FileDialogProps } from "./FileDialog";
export { PathField, type PathFieldProps, type PathPick } from "./PathField";
export { BrowseError, type FileBrowser, type PickMode } from "./fileBrowse";

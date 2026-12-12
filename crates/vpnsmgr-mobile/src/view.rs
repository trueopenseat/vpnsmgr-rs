//! What the Android app draws. Plain data: no SoftEther knowledge is needed
//! to show it.

/// One saved server.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct ServerItem {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    /// Set for a virtual hub administrator login.
    pub hub: Option<String>,
    pub save_password: bool,
    pub connected: bool,
}

/// A label and its value.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct Pair {
    pub label: String,
    pub value: String,
}

/// One option of a choice field.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct Choice {
    pub value: u32,
    pub label: String,
}

/// A value offered for a text field: `label` to show, `value` to fill in.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct Pick {
    pub label: String,
    pub value: String,
}

/// What a field edits, and so which control shows it.
#[derive(uniffi::Enum, Debug, Clone, PartialEq)]
pub enum FieldKind {
    Text,
    Multiline,
    Password,
    Number {
        min: u64,
        max: u64,
    },
    Bool,
    Choice {
        options: Vec<Choice>,
    },
    /// IPv4 address.
    Ipv4,
    /// IPv4 or IPv6 address.
    Ip,
    /// `YYYY-MM-DD [HH:MM[:SS]]` in UTC; empty means never.
    Date,
    ReadOnly,
    /// Numbers separated by commas.
    NumberList,
    /// MAC address, e.g. `5E-11-22-33-44-55`.
    Mac,
    /// Hexadecimal bytes, e.g. `01 A2 FF`.
    Hex,
    /// Text kept as bytes (messages, the config file).
    TextBin,
    /// IPv6 address.
    Ipv6,
    /// A file's contents, as base64 text.
    File,
    /// A heading for the fields after it.
    Section,
}

/// A field's value: text, yes/no, or the value of a choice.
#[derive(uniffi::Enum, Debug, Clone, PartialEq)]
pub enum InputValue {
    Text { text: String },
    Bool { value: bool },
    Choice { value: u32 },
}

#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct FieldView {
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    pub required: bool,
    pub help: Option<String>,
    /// False for read-only fields and for names that can't change once made.
    pub editable: bool,
    /// False when the field does not apply to this object: hide it, but
    /// still send its value back.
    pub visible: bool,
    pub value: InputValue,
    /// Values to pick from for a text field (users, groups, hubs, adapters).
    pub picks: Vec<Pick>,
    pub error: Option<String>,
}

/// A form. `submit` takes one value per field, in this order.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct FormView {
    pub title: String,
    pub ok_label: String,
    pub fields: Vec<FieldView>,
    /// A message for the whole form.
    pub error: Option<String>,
}

/// A file to save: the name to suggest and its contents.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct FileOut {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct TableView {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(uniffi::Enum, Debug, Clone, PartialEq)]
pub enum ScopeKind {
    Server,
    Hub { name: String },
    Switch { name: String },
}

#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct PageEntry {
    pub index: u32,
    pub title: String,
}

/// A server, one of its virtual hubs, or a layer-3 switch: a list of pages.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct ScopeView {
    pub server: String,
    pub scope: ScopeKind,
    pub title: String,
    /// The server scope of a server administrator starts with the dashboard.
    pub dashboard: bool,
    pub pages: Vec<PageEntry>,
}

/// What happens next, after starting an action or answering a question.
#[derive(uniffi::Enum, Debug, Clone, PartialEq)]
pub enum Step {
    /// Nothing more to show.
    Idle,
    /// Ask; then call `answer(true)` or `answer(false)`.
    Confirm {
        title: String,
        text: String,
        ok_label: String,
        cancel_label: String,
        dangerous: bool,
    },
    /// Show a form; then call `submit` or `cancel`.
    Form {
        form: FormView,
    },
    /// The form just submitted has errors: show them on it and keep it open.
    Invalid {
        form: FormView,
    },
    Details {
        title: String,
        rows: Vec<Pair>,
    },
    Table {
        title: String,
        table: TableView,
    },
    /// Save each file with the system file picker.
    SaveFiles {
        files: Vec<FileOut>,
    },
    /// Show a server, hub or switch.
    Open {
        scope: ScopeView,
    },
    Done {
        message: String,
        /// Reload the page the action ran on.
        reload: bool,
        /// Show a page of the current scope by title (after the IPsec question).
        go_to: Option<String>,
        /// Show a hub (after Easy setup).
        open: Option<ScopeView>,
    },
    Failed {
        message: String,
    },
}

#[derive(uniffi::Enum, Debug, Clone, Copy, PartialEq)]
pub enum PageKind {
    List,
    Settings,
    ReadOnly,
    /// Items edited here and written back with Save.
    Items,
}

#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct ActionView {
    pub index: u32,
    pub label: String,
    pub needs_row: bool,
}

/// A warning above a list, with an optional web link and a restart button.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct NoticeView {
    pub text: String,
    pub link_label: Option<String>,
    pub link_url: Option<String>,
    pub restart: bool,
}

/// Buttons of an items page.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct ItemsView {
    pub can_add_delete: bool,
    /// Unsaved changes.
    pub dirty: bool,
    /// "Add rule now" and "Delete rule now", applied on the server at once.
    pub add_now: bool,
    pub delete_now: bool,
}

#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct PageView {
    pub id: u64,
    /// Pass back with a row index, so a refreshed list is not misread.
    pub rows_version: u64,
    pub title: String,
    pub description: Option<String>,
    pub kind: PageKind,
    pub table: TableView,
    pub actions: Vec<ActionView>,
    /// What tapping a row does.
    pub default_action: Option<u32>,
    /// The form of a settings page.
    pub form: Option<FormView>,
    pub notice: Option<NoticeView>,
    pub items: Option<ItemsView>,
    /// Reload every few seconds while shown.
    pub live: bool,
    pub error: Option<String>,
}

#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct DashboardView {
    pub page: u64,
    pub kind: String,
    pub info: Vec<Pair>,
    pub status: Vec<Pair>,
    /// The server's message to administrators.
    pub message: String,
    pub commands: Vec<ActionView>,
    pub easy_setup: bool,
    pub error: Option<String>,
}

#[derive(uniffi::Enum, Debug, Clone, Copy, PartialEq)]
pub enum ItemOp {
    Add,
    Edit,
    Duplicate,
    Delete,
    Up,
    Down,
    AddNow,
    DeleteNow,
}

#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct AboutView {
    pub rows: Vec<Pair>,
    pub check_updates: bool,
}

/// A newer build of the connected server.
#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct UpdateView {
    pub text: String,
    pub url: String,
}

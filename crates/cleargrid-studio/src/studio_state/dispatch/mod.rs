use super::*;

mod data;
mod edit;
mod files_review;
mod format;
mod sheets_view;

impl StudioState {
    pub(super) fn finish_cmd(
        &mut self,
        msg: String,
        data: Option<Value>,
    ) -> Result<CommandResultDto, String> {
        self.status_message = msg.clone();
        Ok(CommandResultDto {
            ok: true,
            message: msg,
            snapshot: self.snapshot(),
            data,
        })
    }

    /// Tauri IPC entrypoint: enforces dialog/recent-file boundaries on `payload.path`
    /// so untrusted WebView code cannot read or overwrite arbitrary filesystem paths.
    pub fn dispatch_ipc(&mut self, cmd: &str, payload: Value) -> Result<CommandResultDto, String> {
        if let Some(raw_path) = payload.get("path").and_then(Value::as_str) {
            match cmd {
                "file.open" => {
                    let allowed = Self::validate_file_path(raw_path, &["xlsx", "xltx", "cgrid", "csv", "tsv"])?;
                    let in_recent = self.recent_files.iter().any(|r| r.path == allowed);
                    if !in_recent {
                        return Err("File path must be opened through the native Open dialog or Recent Files.".to_owned());
                    }
                }
                "file.save" | "file.save_as" | "file.export_xlsx" | "file.export_cgrid"
                | "file.export_csv" | "file.export_tsv" | "data.import_csv" => {
                    return Err("Explicit file path is not allowed over IPC; use the native file dialog.".to_owned());
                }
                _ => {}
            }
        }
        self.dispatch(cmd, payload)
    }

    pub fn dispatch(&mut self, cmd: &str, payload: Value) -> Result<CommandResultDto, String> {
        let mut extra_data: Option<Value> = None;

        if self.settings.macro_recording
            && !matches!(
                cmd,
                "automate.record_toggle" | "automate.replay" | "automate.clear" | "cell.select"
            )
        {
            self.settings.recorded_steps.push(format!("{} {}", cmd, payload));
        }

        self.dispatch_edit(cmd, &payload, &mut extra_data)
            .or_else(|| self.dispatch_format(cmd, &payload, &mut extra_data))
            .or_else(|| self.dispatch_data(cmd, &payload, &mut extra_data))
            .or_else(|| self.dispatch_files_review(cmd, &payload, &mut extra_data))
            .or_else(|| self.dispatch_sheets_view(cmd, &payload, &mut extra_data))
            .unwrap_or_else(|| Err(format!("Unknown command: {}", cmd)))
    }
}

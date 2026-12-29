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

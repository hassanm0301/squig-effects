// SPDX-License-Identifier: GPL-3.0-or-later
//! The local socket of EasyEffects: one command per line.
//!
//! Commands that change something never reply. Each batch of them is therefore followed by a question,
//! whose answer shows that everything before it was handled.

use crate::error::EasyFxError;
use crate::plugin::{Address, PluginId};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// EasyEffects reads lines into a buffer of 1,024 bytes.
const MAX_LINE: usize = 1022;
/// A batch must arrive in one piece, because EasyEffects does not wait for the rest of a line.
const MAX_BATCH: usize = 60;
const TIMEOUT: Duration = Duration::from_secs(5);
const LAST_PRESET: &str = "get_last_loaded_preset:output";

pub struct Connection {
    stream: BufReader<UnixStream>,
}

impl Connection {
    pub fn open(socket: &Path) -> Result<Self, EasyFxError> {
        let stream = UnixStream::connect(socket).map_err(|error| {
            tracing::debug!("no connection to EasyEffects: {error}");
            EasyFxError::NotRunning
        })?;
        stream
            .set_read_timeout(Some(TIMEOUT))
            .and_then(|()| stream.set_write_timeout(Some(TIMEOUT)))
            .map_err(failure)?;
        Ok(Self {
            stream: BufReader::new(stream),
        })
    }

    /// Sends commands that do not reply, and waits until EasyEffects has handled them.
    pub fn send(&mut self, commands: &[String]) -> Result<(), EasyFxError> {
        for batch in commands.chunks(MAX_BATCH) {
            self.write(batch.iter().map(String::as_str).chain([LAST_PRESET]))?;
            self.read_line()?;
        }
        Ok(())
    }

    /// Sends questions and returns one answer for each.
    pub fn ask(&mut self, questions: &[String]) -> Result<Vec<String>, EasyFxError> {
        let mut answers = Vec::with_capacity(questions.len());
        for batch in questions.chunks(MAX_BATCH) {
            self.write(batch.iter().map(String::as_str))?;
            for _ in batch {
                answers.push(self.read_line()?);
            }
        }
        Ok(answers)
    }

    /// Reads settings. `None` means that this version of EasyEffects does not have the setting or effect.
    pub fn get(&mut self, addresses: &[Address]) -> Result<Vec<Option<String>>, EasyFxError> {
        let questions: Vec<_> = addresses.iter().map(|a| format!("get_{a}")).collect();
        let answers = self.ask(&questions)?;
        Ok(answers
            .into_iter()
            .map(|answer| {
                let missing = matches!(
                    answer.as_str(),
                    "error_plugin_not_found" | "error_property_not_found"
                );
                (!missing).then_some(answer)
            })
            .collect())
    }

    /// Changes settings, in order. Empty texts cannot be sent and are left out.
    pub fn set<'a>(
        &mut self,
        values: impl IntoIterator<Item = (&'a Address, &'a str)>,
    ) -> Result<(), EasyFxError> {
        let commands: Vec<_> = values
            .into_iter()
            .filter(|(_, value)| !value.is_empty())
            .map(|(address, value)| format!("set_{address}:{value}"))
            .collect();
        self.send(&commands)
    }

    /// Whether an effect is in the output chain.
    pub fn has(&mut self, plugins: &[PluginId]) -> Result<Vec<bool>, EasyFxError> {
        let questions: Vec<_> = plugins
            .iter()
            .map(|p| format!("get_{}", Address::new(p, "bypass")))
            .collect();
        let answers = self.ask(&questions)?;
        Ok(answers
            .iter()
            .map(|a| a != "error_plugin_not_found")
            .collect())
    }

    /// The name of the preset loaded last. Empty if there is none or if loading it failed.
    pub fn last_preset(&mut self) -> Result<String, EasyFxError> {
        self.write([LAST_PRESET])?;
        self.read_line()
    }

    pub fn load_preset(&mut self, name: &str) -> Result<(), EasyFxError> {
        self.send(&[format!("load_preset:output:{name}")])?;
        match self.last_preset()? {
            last if last == name => Ok(()),
            _ => Err(EasyFxError::NotLoaded(name.to_owned())),
        }
    }

    /// Whether all effects are switched off.
    pub fn bypassed(&mut self) -> Result<bool, EasyFxError> {
        self.write(["get_global_bypass"])?;
        // The only answer without a line end.
        let mut answer = [0];
        self.stream.read_exact(&mut answer).map_err(failure)?;
        match answer[0] {
            b'1' => Ok(true),
            b'2' => Ok(false),
            other => Err(EasyFxError::Unexpected(char::from(other).to_string())),
        }
    }

    pub fn set_bypassed(&mut self, bypassed: bool) -> Result<(), EasyFxError> {
        self.send(&[format!("global_bypass:{}", u8::from(bypassed))])
    }

    fn write<'a>(&mut self, lines: impl IntoIterator<Item = &'a str>) -> Result<(), EasyFxError> {
        let mut batch = String::new();
        for line in lines {
            if line.len() > MAX_LINE || line.contains('\n') {
                return Err(EasyFxError::Unexpected(format!("cannot send {line:?}")));
            }
            batch.push_str(line);
            batch.push('\n');
        }
        self.stream
            .get_mut()
            .write_all(batch.as_bytes())
            .map_err(failure)
    }

    fn read_line(&mut self) -> Result<String, EasyFxError> {
        let mut line = Vec::new();
        self.stream.read_until(b'\n', &mut line).map_err(failure)?;
        if line.pop() != Some(b'\n') {
            return Err(EasyFxError::Stopped);
        }
        String::from_utf8(line).map_err(|_| EasyFxError::Unexpected("not UTF-8".to_owned()))
    }
}

fn failure(error: std::io::Error) -> EasyFxError {
    match error.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => EasyFxError::NoAnswer,
        ErrorKind::BrokenPipe | ErrorKind::ConnectionReset | ErrorKind::UnexpectedEof => {
            EasyFxError::Stopped
        }
        _ => EasyFxError::Unexpected(error.to_string()),
    }
}

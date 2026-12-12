// SPDX-License-Identifier: AGPL-3.0-only
//! Outputs that change size, as when a sender switches a monitor to another
//! mode to suit the receiver that shows it.

use vitral_proto::Message;

use crate::{check_size, Engine, EngineError};

impl Engine {
    /// Returns true once at least one output has been added.
    pub fn has_outputs(&self) -> bool {
        !self.outputs.is_empty()
    }

    /// Resizes `output` to `width` by `height` pixels.
    ///
    /// The receiver clears the output's picture to black and composes it
    /// whole at the next commit. The output's layers stay; the caller
    /// replaces those that no longer fit.
    pub fn resize_output(
        &mut self,
        output: u16,
        width: u32,
        height: u32,
        refresh_mhz: u32,
    ) -> Result<(), EngineError> {
        self.connected()?;
        check_size(width, height)?;
        if !self.outputs.contains_key(&output) {
            return Err(EngineError::UnknownOutput(output));
        }
        self.queue.push(Message::OutputConfig {
            output,
            width,
            height,
            refresh_mhz,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use vitral_proto::caps;

    use super::*;
    use crate::EngineConfig;

    fn engine() -> Engine {
        let mut e = crate::testing::connected(EngineConfig::default(), caps::ALL);
        e.add_output(0, 1920, 1080, 60_000).unwrap();
        e.commit(0, 0).unwrap();
        e
    }

    #[test]
    fn an_output_takes_another_size() {
        let mut e = engine();
        e.resize_output(0, 2560, 1600, 60_000).unwrap();
        let msgs = e.commit(0, 0).unwrap();
        assert!(msgs.contains(&Message::OutputConfig {
            output: 0,
            width: 2560,
            height: 1600,
            refresh_mhz: 60_000,
        }));
    }

    #[test]
    fn only_a_known_output_takes_a_size_it_may_have() {
        let mut e = engine();
        assert!(matches!(
            e.resize_output(3, 800, 600, 0),
            Err(EngineError::UnknownOutput(3))
        ));
        assert!(e.resize_output(0, 0, 600, 0).is_err());
    }
}

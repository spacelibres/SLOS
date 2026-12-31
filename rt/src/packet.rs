//! Lower priority, run-to-completion job, preemptible by the acquisition timer.
use slos_ipc::{
    Subscriber,
    stream::{Block, COUNT, Error, Format, Sink},
};

pub struct Packetizer<'a> {
    input: Subscriber<'a>,
    output: Sink<'a>,
    block: Block,
    used: usize,
    previous: Option<(u64, u64, u32)>,
}

impl<'a> Packetizer<'a> {
    pub fn new(input: Subscriber<'a>, output: Sink<'a>, period_ns: core::num::NonZeroU32) -> Self {
        Self {
            input,
            output,
            block: Block {
                format: Format::Adc12,
                first: 0,
                start_us: 0,
                period_ns: period_ns.get(),
                dropped_blocks: 0,
                gaps: 0,
                words: [0; COUNT],
            },
            used: 0,
            previous: None,
        }
    }
    /// Acquisition timestamp of the most recently accepted sample.
    pub fn last_start_us(&self) -> Option<u64> {
        self.previous.map(|(_, t, _)| t)
    }

    /// Consume at most one input. Restart partial blocks after any gap.
    pub fn step(&mut self) -> Result<bool, Error> {
        let Some(s) = self.input.try_take() else {
            return Ok(false);
        };
        if s.adc > 4095 || s.number == 0 {
            return Err(Error::Invalid);
        }
        if let Some((prev, t, missed)) = self.previous {
            if s.number <= prev || s.start_us <= t || s.missed < missed {
                return Err(Error::Invalid);
            }
            if s.number - prev != 1 || s.missed != missed || s.missed == u32::MAX {
                self.block.gaps = self.block.gaps.saturating_add(1);
                self.used = 0;
            }
        }
        self.previous = Some((s.number, s.start_us, s.missed));
        if self.used == 0 {
            self.block.first = s.number;
            self.block.start_us = s.start_us;
        }
        self.block.words[self.used] = u32::from(s.adc);
        self.used += 1;
        if self.used == COUNT {
            self.used = 0;
            match self.output.push(&self.block) {
                Ok(()) => {}
                Err(Error::Full) => {
                    self.block.dropped_blocks = self.block.dropped_blocks.saturating_add(1)
                }
                Err(e) => return Err(e),
            }
        }
        Ok(true)
    }
}

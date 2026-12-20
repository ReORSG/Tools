use std::{collections::VecDeque, sync::Arc};
use tools_platform::AudioRevision;

const CACHE_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone)]
pub(super) struct PreparedAudio {
    pub hash: String,
    pub bytes: Arc<[u8]>,
}

struct Entry {
    revision: AudioRevision,
    audio: PreparedAudio,
}

#[derive(Default)]
pub(super) struct AudioCache {
    entries: VecDeque<Entry>,
    bytes: usize,
}

impl AudioCache {
    pub fn get(&mut self, revision: &AudioRevision) -> Result<Option<PreparedAudio>, String> {
        let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.revision.source() == revision.source())
        else {
            return Ok(None);
        };
        let matches = self.entries[index]
            .revision
            .matches(revision)
            .map_err(|error| error.to_string())?;
        let entry = self.entries.remove(index).unwrap();
        if matches {
            let audio = entry.audio.clone();
            self.entries.push_back(entry);
            Ok(Some(audio))
        } else {
            self.bytes -= entry.audio.bytes.len();
            Ok(None)
        }
    }

    pub fn insert(&mut self, revision: AudioRevision, audio: PreparedAudio) {
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.revision.source() == revision.source())
        {
            let previous = self.entries.remove(index).unwrap();
            self.bytes -= previous.audio.bytes.len();
        }
        // A single large recording can still be replayed from memory. Evict
        // older entries to keep the cache within the usual budget.
        let size = audio.bytes.len();
        let capacity = CACHE_BYTES.max(size);
        while self.bytes > capacity - size {
            let previous = self.entries.pop_front().unwrap();
            self.bytes -= previous.audio.bytes.len();
        }
        self.bytes += size;
        self.entries.push_back(Entry { revision, audio });
    }
}

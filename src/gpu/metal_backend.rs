use super::INPUT_WORDS;
use anyhow::{Context, Result, ensure};
use metal::{
    Buffer, CommandQueue, CompileOptions, ComputePipelineState, MTLCommandBufferStatus,
    MTLResourceOptions, MTLSize, objc::rc::autoreleasepool,
};

pub fn inventory() -> String {
    std::process::Command::new("/bin/sh")
        .args(["-c", include_str!("mac-inventory.sh")])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Metal inventory unavailable".into())
}

pub struct Device {
    queue: CommandQueue,
    pipeline: ComputePipelineState,
    hit: Buffer,
    pub name: String,
}

impl Device {
    pub fn new() -> Result<Self> {
        autoreleasepool(|| {
            let dev = metal::Device::system_default().context("no Metal GPU available")?;
            let library = dev
                .new_library_with_source(include_str!("hash.kernel"), &CompileOptions::new())
                .map_err(anyhow::Error::msg)?;
            let function = library
                .get_function("search_nonce", None)
                .map_err(anyhow::Error::msg)?;
            let pipeline = dev
                .new_compute_pipeline_state_with_function(&function)
                .map_err(anyhow::Error::msg)?;
            Ok(Self {
                queue: dev.new_command_queue(),
                pipeline,
                hit: dev.new_buffer(4, MTLResourceOptions::StorageModeShared),
                name: format!("Metal · {}", dev.name()),
            })
        })
    }

    pub fn search(&mut self, words: &[u32; INPUT_WORDS]) -> Result<Option<u32>> {
        autoreleasepool(|| {
            let ptr = self.hit.contents().cast::<u32>();
            // SAFETY: shared four-byte buffer, exclusively accessed between completed commands.
            unsafe { ptr.write(u32::MAX) };
            let cmd = self.queue.new_command_buffer();
            let encoder = cmd.new_compute_command_encoder();
            encoder.set_compute_pipeline_state(&self.pipeline);
            encoder.set_bytes(
                0,
                std::mem::size_of_val(words) as u64,
                words.as_ptr().cast(),
            );
            encoder.set_buffer(1, Some(&self.hit), 0);
            let width = self.pipeline.thread_execution_width();
            let groups = u64::from(words[20]).div_ceil(width);
            encoder.dispatch_thread_groups(MTLSize::new(groups, 1, 1), MTLSize::new(width, 1, 1));
            encoder.end_encoding();
            cmd.commit();
            cmd.wait_until_completed();
            ensure!(
                cmd.status() == MTLCommandBufferStatus::Completed,
                "Metal mining command failed"
            );
            // SAFETY: the GPU has finished writing the shared result.
            let index = unsafe { ptr.read() };
            Ok((index != u32::MAX).then_some(index))
        })
    }
}

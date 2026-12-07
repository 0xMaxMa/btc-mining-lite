use super::INPUT_WORDS;
use anyhow::{Result, ensure};
use cudarc::{
    driver::{
        CudaContext, CudaFunction, CudaSlice, CudaStream, LaunchConfig, PushKernelArg, result, sys,
    },
    nvrtc::Ptx,
};
use std::sync::Arc;

// CUDA reports multiprocessors and the compute capability. Convert only known
// architectures using NVIDIA's cuda-samples helper_cuda.h (cores per SM).
fn cuda_cores(major: i32, minor: i32, sms: i32) -> Option<i32> {
    let per_sm = match (major, minor) {
        (3, 0 | 2 | 5 | 7) => 192,
        (6, 0) | (7, 0 | 2 | 5) | (8, 0) => 64,
        (5, 0 | 2 | 3)
        | (6, 1 | 2)
        | (8, 6 | 7 | 9)
        | (9, 0)
        | (10, 0 | 1 | 3 | 7)
        | (11, 0)
        | (12, 0 | 1) => 128,
        _ => return None,
    };
    sms.checked_mul(per_sm)
}

pub fn inventory() -> String {
    // SAFETY: only load the system driver when present; no CUDA context is created.
    if unsafe { sys::is_culib_present() }
        && result::init().is_ok()
        && let Ok(dev) = result::device::get(0)
        && let Ok(name) = result::device::get_name(dev)
    {
        use sys::CUdevice_attribute_enum::*;
        // SAFETY: dev is a device handle returned by cuDeviceGet.
        let attr = |key| unsafe { result::device::get_attribute(dev, key) }.ok();
        let cores = attr(CU_DEVICE_ATTRIBUTE_MULTIPROCESSOR_COUNT).and_then(|sms| {
            cuda_cores(
                attr(CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MAJOR)?,
                attr(CU_DEVICE_ATTRIBUTE_COMPUTE_CAPABILITY_MINOR)?,
                sms,
            )
        });
        let name = name.trim_start_matches("NVIDIA GeForce ");
        return cores.map_or_else(
            || format!("{name} (cores n/a)"),
            |n| format!("{name} ({n} CUDA cores)"),
        );
    }
    if crate::node_usage::compose_miner() {
        if let Ok(host) = std::env::var("BTC_MAC_HOST_GPU")
            && !host.is_empty()
        {
            return format!("Mac: {host}");
        }
        return "No CUDA device exposed · cores n/a".into();
    }
    "No accessible CUDA device · cores n/a".into()
}

pub struct Device {
    stream: Arc<CudaStream>,
    function: CudaFunction,
    input: CudaSlice<u32>,
    hit: CudaSlice<u32>,
    pub name: String,
}

impl Device {
    pub fn new() -> Result<Self> {
        if crate::node_usage::compose_miner()
            && std::env::var("BTC_MAC_HOST_GPU").is_ok_and(|s| !s.is_empty())
        {
            anyhow::bail!("use Metal on macOS");
        }
        // SAFETY: probe the system CUDA driver before making CUDA calls.
        ensure!(
            unsafe { sys::is_culib_present() },
            "NVIDIA driver unavailable"
        );
        let ctx = CudaContext::new(0)?;
        let name = ctx.name()?;
        let name = format!("CUDA · {}", name.trim_start_matches("NVIDIA GeForce "));
        let stream = ctx.default_stream();
        let module = ctx.load_module(Ptx::from_src(include_str!("hash.ptx")))?;
        let function = module.load_function("search_nonce")?;
        let input = stream.alloc_zeros(INPUT_WORDS)?;
        let hit = stream.alloc_zeros(1)?;
        Ok(Self {
            stream,
            function,
            input,
            hit,
            name,
        })
    }

    pub fn search(&mut self, words: &[u32; INPUT_WORDS]) -> Result<Option<u32>> {
        self.stream.memcpy_htod(words, &mut self.input)?;
        self.stream.memcpy_htod(&[u32::MAX], &mut self.hit)?;
        let mut launch = self.stream.launch_builder(&self.function);
        launch.arg(&self.input);
        launch.arg(&mut self.hit);
        // SAFETY: the two buffers match the kernel ABI; padded lanes exit before accessing results.
        unsafe { launch.launch(LaunchConfig::for_num_elems(words[20])) }?;
        let mut result = [u32::MAX];
        self.stream.memcpy_dtoh(&self.hit, &mut result)?;
        self.stream.synchronize()?;
        Ok((result[0] != u32::MAX).then_some(result[0]))
    }
}

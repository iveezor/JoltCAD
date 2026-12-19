//! Measure completed submissions. Queueing time alone is not GPU time.
use super::super::gpu::Gpu;
use super::*;
use std::sync::atomic::Ordering;
use wgpu as w;
pub(super) struct Device {
    pub label: String,
    gpu: Gpu,
    shader: w::ComputePipeline,
}
impl Device {
    pub(super) fn open() -> Res<Self> {
        let gpu = Gpu::open()?;
        let module = gpu
            .device
            .create_shader_module(w::include_wgsl!("passes.wgsl"));
        let shader = gpu
            .device
            .create_compute_pipeline(&w::ComputePipelineDescriptor {
                label: Some("JoltCAD compute probe"),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
        if gpu.failed.load(Ordering::Acquire) {
            return Err("compute pipeline failed".into());
        }
        Ok(Self {
            label: gpu.name.clone(),
            gpu,
            shader,
        })
    }
    fn finish(&self, idx: w::SubmissionIndex) -> Res<()> {
        self.gpu
            .device
            .poll(w::PollType::Wait {
                submission_index: Some(idx),
                timeout: Some(Duration::from_secs(10)),
            })
            .map_err(|e| e.to_string())?;
        if self.gpu.failed.load(Ordering::Acquire) {
            return Err("compute device lost".into());
        }
        Ok(())
    }
    pub(super) fn run(&self, data: &Data<'_>, runs: usize) -> Res<DeviceRun> {
        use w::BufferUsages as U;
        if self.gpu.failed.load(Ordering::Acquire) {
            return Err("compute device lost".into());
        }
        let device = &self.gpu.device;
        let q = &self.gpu.queue;
        let size = std::mem::size_of_val(data.input);
        let total = data.input.len();
        if total == 0 || size > device.limits().max_storage_buffer_binding_size as usize {
            return Err("sample too large for GPU storage limit".into());
        }
        let make = |size: usize, usage| {
            device.create_buffer(&w::BufferDescriptor {
                label: None,
                size: size as u64,
                usage,
                mapped_at_creation: false,
            })
        };
        let src = make(size, U::STORAGE | U::COPY_DST);
        let bones: Vec<_> = data.bones.iter().map(|m| m.to_cols_array_2d()).collect();
        let bone_data = bytemuck::cast_slice(&bones);
        let palette = make(bone_data.len(), U::STORAGE | U::COPY_DST);
        let params = make(16, U::UNIFORM | U::COPY_DST);
        let dst = make(total * 16, U::STORAGE | U::COPY_SRC);
        let read = make(total * 16, U::MAP_READ | U::COPY_DST);
        let bindings = device.create_bind_group(&w::BindGroupDescriptor {
            label: None,
            layout: &self.shader.get_bind_group_layout(0),
            entries: &[&src, &palette, &params, &dst]
                .iter()
                .enumerate()
                .map(|(i, b)| w::BindGroupEntry {
                    binding: i as u32,
                    resource: b.as_entire_binding(),
                })
                .collect::<Vec<_>>(),
        });
        let t = Instant::now();
        q.write_buffer(&src, 0, bytemuck::cast_slice(data.input));
        q.write_buffer(&palette, 0, bone_data);
        q.write_buffer(
            &params,
            0,
            bytemuck::cast_slice(&[
                data.film.0 as u32,
                data.film.1 as u32,
                total as u32,
                data.pass as u32,
            ]),
        );
        self.finish(q.submit([]))?;
        let upload = elapsed(t);
        let mut times = Vec::new();
        for i in 0..=runs {
            operation::checkpoint()?;
            let t = Instant::now();
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&self.shader);
                pass.set_bind_group(0, &bindings, &[]);
                pass.dispatch_workgroups((total as u32).div_ceil(128), 1, 1);
            }
            self.finish(q.submit([encoder.finish()]))?;
            if i != 0 {
                times.push(elapsed(t));
            }
        }
        let t = Instant::now();
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&dst, 0, &read, 0, total as u64 * 16);
        let submission = q.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        read.map_async(w::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        self.finish(submission)?;
        rx.try_recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let pixels = {
            let view = read.get_mapped_range(..).map_err(|e| e.to_string())?;
            bytemuck::cast_slice(&view).to_vec()
        };
        read.unmap();
        Ok(DeviceRun {
            pixels,
            elapsed: times,
            upload,
            read: elapsed(t),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires hardware. Destroys only the private test device"]
    fn lost_device_keeps_cpu_result() {
        let mut run = Run::new("auto", 1).unwrap();
        let device = run.device.as_ref().expect("hardware adapter required");
        device.gpu.device.destroy();
        let points = [[[0., 0., 0., 1.]; 4]; 16];
        let data = Data {
            input: &points,
            bones: &[Mat4::IDENTITY],
            film: (4, 4),
            pass: 7,
        };
        let expected = cpu_frame(&data);
        assert_eq!(run.pass(data, 0.001).unwrap(), expected);
        assert!(run.device.is_none());
        assert!(run.reason.is_some());
        let cpu = Data {
            input: &points,
            bones: &[Mat4::IDENTITY],
            film: (4, 4),
            pass: 7,
        };
        assert_eq!(run.pass(cpu, 0.001).unwrap(), expected);
    }
}

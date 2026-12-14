use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Media::MediaFoundation::{
    IMFMediaBuffer, IMFSample, IMFSourceReader, MFCreateAttributes, MFCreateSourceReaderFromURL,
    MFMediaType_Video, MFStartup, MFVideoFormat_RGB32, MF_API_VERSION,
    MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READERF_ENDOFSTREAM,
    MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

pub struct VideoPlayerMf {
    reader: IMFSourceReader,
    pub width: u32,
    pub height: u32,
    frame_rgba: Vec<u8>,
    frame_interval: Duration,
    next_frame_at: Instant,
}

impl VideoPlayerMf {
    pub fn open(path: &Path, target_fps: u32) -> Result<Self, Box<dyn std::error::Error>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_API_VERSION, 0)?;

            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 2)?;
            let attrs = attrs.ok_or("MFCreateAttributes failed")?;
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;

            let abs_path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            let url = HSTRING::from(abs_path.to_string_lossy().as_ref());
            let reader = MFCreateSourceReaderFromURL(&url, &attrs)?;

            // Configure output type to RGB32 (BGRA in memory)
            let media_type = windows::Win32::Media::MediaFoundation::MFCreateMediaType()?;
            media_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            media_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader.SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                None,
                &media_type,
            )?;

            let actual_type =
                reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)?;
            let frame_size = actual_type.GetUINT64(&windows::Win32::Media::MediaFoundation::MF_MT_FRAME_SIZE)?;
            let width = (frame_size >> 32) as u32;
            let height = (frame_size & 0xFFFF_FFFF) as u32;

            let fps = target_fps.max(1) as u64;
            Ok(Self {
                reader,
                width: width.max(1),
                height: height.max(1),
                frame_rgba: vec![0u8; (width.max(1) * height.max(1) * 4) as usize],
                frame_interval: Duration::from_millis(1000 / fps),
                next_frame_at: Instant::now(),
            })
        }
    }

    pub fn poll_frame(&mut self, now: Instant) -> Option<&[u8]> {
        if now < self.next_frame_at {
            return None;
        }
        self.next_frame_at = now + self.frame_interval;

        unsafe {
            let mut flags = 0u32;
            let mut sample: Option<IMFSample> = None;
            if self
                .reader
                .ReadSample(
                    MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )
                .is_err()
            {
                return None;
            }

            if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                let pos = Default::default();
                let _ = self.reader.SetCurrentPosition(
                    &windows::core::GUID::zeroed(),
                    &pos,
                );
                return None;
            }

            let sample = sample?;
            let buffer: IMFMediaBuffer = sample.ConvertToContiguousBuffer().ok()?;
            let mut data_ptr = std::ptr::null_mut();
            let mut cur_len = 0u32;
            buffer.Lock(&mut data_ptr, None, Some(&mut cur_len)).ok()?;

            let expected = (self.width * self.height * 4) as usize;
            let copy_len = expected.min(cur_len as usize);
            if !data_ptr.is_null() && copy_len > 0 {
                let src = std::slice::from_raw_parts(data_ptr, copy_len);
                // Convert BGRA -> RGBA in-place during copy
                for (dst_px, src_px) in self.frame_rgba[..copy_len]
                    .chunks_exact_mut(4)
                    .zip(src.chunks_exact(4))
                {
                    dst_px[0] = src_px[2];
                    dst_px[1] = src_px[1];
                    dst_px[2] = src_px[0];
                    dst_px[3] = 255;
                }
            }

            let _ = buffer.Unlock();
            Some(&self.frame_rgba)
        }
    }
}

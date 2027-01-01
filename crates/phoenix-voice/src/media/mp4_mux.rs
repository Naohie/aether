//! Pure-Rust ISO-BMFF (`.mp4`) faststart muxer for H.264 Annex-B access units.

use crate::rtp::h264::{NAL_AUD, NAL_IDR, NAL_PPS, NAL_SPS, nal_type, split_annex_b};

const NAL_FILLER: u8 = 12;
const SAMPLE_DELTA: u32 = 1000;

/// Muxes H.264 Annex-B access units into a faststart (`moov` before `mdat`) `.mp4` byte buffer.
pub fn mux_h264_mp4(frames: &[impl AsRef<[u8]>], width: u32, height: u32, fps: u32) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err("No video frames to mux.".into());
    }
    if width == 0 || height == 0 || width > u32::from(u16::MAX) || height > u32::from(u16::MAX) {
        return Err(format!("Invalid video dimensions: {width}x{height}."));
    }
    if fps == 0 {
        return Err("Invalid frame rate: 0.".into());
    }

    let mut sps: Option<Vec<u8>> = None;
    let mut pps: Option<Vec<u8>> = None;
    let mut mdat_payload = Vec::new();
    let mut sample_sizes: Vec<u32> = Vec::with_capacity(frames.len());
    let mut sync_samples: Vec<u32> = Vec::new();

    for frame in frames {
        let nals = split_annex_b(frame.as_ref());
        let sample_start = mdat_payload.len();
        let mut is_idr = false;

        for nal in nals {
            match nal_type(nal) {
                NAL_AUD | NAL_FILLER => {}
                NAL_SPS => {
                    if sps.is_none() {
                        sps = Some(nal.to_vec());
                    }
                }
                NAL_PPS => {
                    if pps.is_none() {
                        pps = Some(nal.to_vec());
                    }
                }
                kind => {
                    if kind == NAL_IDR {
                        is_idr = true;
                    }
                    let nal_len = u32::try_from(nal.len()).map_err(|_| "NAL unit exceeds 4 GiB.".to_string())?;
                    mdat_payload.extend_from_slice(&nal_len.to_be_bytes());
                    mdat_payload.extend_from_slice(nal);
                }
            }
        }

        let sample_len = mdat_payload.len() - sample_start;
        if sample_len == 0 {
            continue;
        }
        let sample_len_u32 = u32::try_from(sample_len).map_err(|_| "Video sample exceeds 4 GiB.".to_string())?;
        sample_sizes.push(sample_len_u32);
        if is_idr {
            sync_samples.push(sample_sizes.len() as u32);
        }
    }

    let sps = sps.ok_or_else(|| "Missing H.264 SPS parameter set.".to_string())?;
    let pps = pps.ok_or_else(|| "Missing H.264 PPS parameter set.".to_string())?;
    if sps.len() < 4 {
        return Err("H.264 SPS is too short for avcC header.".into());
    }
    if sample_sizes.is_empty() {
        return Err("No encodable video samples found.".into());
    }
    if sps.len() > usize::from(u16::MAX) || pps.len() > usize::from(u16::MAX) {
        return Err("H.264 parameter set exceeds 64 KiB.".into());
    }

    let timescale = fps.saturating_mul(SAMPLE_DELTA);
    let total_duration = u64::from(sample_sizes.len() as u32) * u64::from(SAMPLE_DELTA);
    let duration_u32 = u32::try_from(total_duration).map_err(|_| "Clip duration overflows MP4 header.".to_string())?;

    let mut ftyp = Vec::with_capacity(32);
    write_ftyp(&mut ftyp);

    let mdat_header_len = if 8u64 + mdat_payload.len() as u64 <= u64::from(u32::MAX) { 8usize } else { 16usize };

    // Pass 1: measure moov with a 32-bit stco table; switch to co64 if payload offset overflows u32.
    let mut use_co64 = false;
    let mut moov = build_moov(
        width,
        height,
        timescale,
        duration_u32,
        &sps,
        &pps,
        &sample_sizes,
        &sync_samples,
        0,
        use_co64,
    );
    let mut chunk_offset = ftyp.len() as u64 + moov.len() as u64 + mdat_header_len as u64;
    if chunk_offset > u64::from(u32::MAX) {
        use_co64 = true;
        moov = build_moov(
            width,
            height,
            timescale,
            duration_u32,
            &sps,
            &pps,
            &sample_sizes,
            &sync_samples,
            0,
            use_co64,
        );
        chunk_offset = ftyp.len() as u64 + moov.len() as u64 + mdat_header_len as u64;
    }

    // Pass 2: emit moov with the exact final chunk offset into mdat.
    let moov_len = moov.len();
    moov = build_moov(
        width,
        height,
        timescale,
        duration_u32,
        &sps,
        &pps,
        &sample_sizes,
        &sync_samples,
        chunk_offset,
        use_co64,
    );
    debug_assert_eq!(moov.len(), moov_len);

    let mut out = Vec::with_capacity(ftyp.len() + moov.len() + mdat_header_len + mdat_payload.len());
    out.extend_from_slice(&ftyp);
    out.extend_from_slice(&moov);
    if mdat_header_len == 8 {
        let size = (8 + mdat_payload.len()) as u32;
        out.extend_from_slice(&size.to_be_bytes());
        out.extend_from_slice(b"mdat");
    } else {
        let size = 16u64 + mdat_payload.len() as u64;
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(b"mdat");
        out.extend_from_slice(&size.to_be_bytes());
    }
    out.extend_from_slice(&mdat_payload);
    Ok(out)
}

fn write_box(out: &mut Vec<u8>, kind: &[u8; 4], build: impl FnOnce(&mut Vec<u8>)) {
    let start = out.len();
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(kind);
    build(out);
    let len = (out.len() - start) as u32;
    out[start..start + 4].copy_from_slice(&len.to_be_bytes());
}

fn write_full_box(out: &mut Vec<u8>, kind: &[u8; 4], version: u8, flags: u32, build: impl FnOnce(&mut Vec<u8>)) {
    write_box(out, kind, |b| {
        b.push(version);
        let f = flags.to_be_bytes();
        b.extend_from_slice(&f[1..4]);
        build(b);
    });
}

fn write_unity_matrix(out: &mut Vec<u8>) {
    for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        out.extend_from_slice(&v.to_be_bytes());
    }
}

fn write_ftyp(out: &mut Vec<u8>) {
    write_box(out, b"ftyp", |b| {
        b.extend_from_slice(b"isom");
        b.extend_from_slice(&0x0000_0200u32.to_be_bytes());
        b.extend_from_slice(b"isom");
        b.extend_from_slice(b"iso2");
        b.extend_from_slice(b"avc1");
        b.extend_from_slice(b"mp41");
    });
}

#[allow(clippy::too_many_arguments)]
fn build_moov(
    width: u32,
    height: u32,
    timescale: u32,
    duration: u32,
    sps: &[u8],
    pps: &[u8],
    sample_sizes: &[u32],
    sync_samples: &[u32],
    chunk_offset: u64,
    use_co64: bool,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(512 + sample_sizes.len() * 4 + sync_samples.len() * 4);
    write_box(&mut out, b"moov", |b| {
        write_mvhd(b, timescale, duration);
        write_trak(b, width, height, timescale, duration, sps, pps, sample_sizes, sync_samples, chunk_offset, use_co64);
    });
    out
}

fn write_mvhd(out: &mut Vec<u8>, timescale: u32, duration: u32) {
    write_full_box(out, b"mvhd", 0, 0, |b| {
        b.extend_from_slice(&0u32.to_be_bytes()); // creation_time
        b.extend_from_slice(&0u32.to_be_bytes()); // modification_time
        b.extend_from_slice(&timescale.to_be_bytes());
        b.extend_from_slice(&duration.to_be_bytes());
        b.extend_from_slice(&0x0001_0000u32.to_be_bytes()); // rate 1.0
        b.extend_from_slice(&0x0100u16.to_be_bytes()); // volume 1.0
        b.extend_from_slice(&[0u8; 10]); // reserved
        write_unity_matrix(b);
        b.extend_from_slice(&[0u8; 24]); // pre_defined
        b.extend_from_slice(&2u32.to_be_bytes()); // next_track_id
    });
}

#[allow(clippy::too_many_arguments)]
fn write_trak(
    out: &mut Vec<u8>,
    width: u32,
    height: u32,
    timescale: u32,
    duration: u32,
    sps: &[u8],
    pps: &[u8],
    sample_sizes: &[u32],
    sync_samples: &[u32],
    chunk_offset: u64,
    use_co64: bool,
) {
    write_box(out, b"trak", |b| {
        write_tkhd(b, width, height, duration);
        write_box(b, b"mdia", |b| {
            write_mdhd(b, timescale, duration);
            write_hdlr(b);
            write_box(b, b"minf", |b| {
                write_full_box(b, b"vmhd", 0, 1, |b| {
                    b.extend_from_slice(&[0u8; 8]); // graphicsmode + opcolor
                });
                write_box(b, b"dinf", |b| {
                    write_full_box(b, b"dref", 0, 0, |b| {
                        b.extend_from_slice(&1u32.to_be_bytes());
                        write_full_box(b, b"url ", 0, 1, |_| {});
                    });
                });
                write_stbl(b, width, height, sps, pps, sample_sizes, sync_samples, chunk_offset, use_co64);
            });
        });
    });
}

fn write_tkhd(out: &mut Vec<u8>, width: u32, height: u32, duration: u32) {
    // flags: 0x000003 = track_enabled | track_in_movie
    write_full_box(out, b"tkhd", 0, 0x00_0003, |b| {
        b.extend_from_slice(&0u32.to_be_bytes()); // creation_time
        b.extend_from_slice(&0u32.to_be_bytes()); // modification_time
        b.extend_from_slice(&1u32.to_be_bytes()); // track_id
        b.extend_from_slice(&0u32.to_be_bytes()); // reserved
        b.extend_from_slice(&duration.to_be_bytes());
        b.extend_from_slice(&[0u8; 8]); // reserved
        b.extend_from_slice(&0u16.to_be_bytes()); // layer
        b.extend_from_slice(&0u16.to_be_bytes()); // alternate_group
        b.extend_from_slice(&0u16.to_be_bytes()); // volume (video = 0)
        b.extend_from_slice(&0u16.to_be_bytes()); // reserved
        write_unity_matrix(b);
        b.extend_from_slice(&(width << 16).to_be_bytes());
        b.extend_from_slice(&(height << 16).to_be_bytes());
    });
}

fn write_mdhd(out: &mut Vec<u8>, timescale: u32, duration: u32) {
    write_full_box(out, b"mdhd", 0, 0, |b| {
        b.extend_from_slice(&0u32.to_be_bytes()); // creation_time
        b.extend_from_slice(&0u32.to_be_bytes()); // modification_time
        b.extend_from_slice(&timescale.to_be_bytes());
        b.extend_from_slice(&duration.to_be_bytes());
        b.extend_from_slice(&0x55C4u16.to_be_bytes()); // language "und"
        b.extend_from_slice(&0u16.to_be_bytes()); // pre_defined
    });
}

fn write_hdlr(out: &mut Vec<u8>) {
    write_full_box(out, b"hdlr", 0, 0, |b| {
        b.extend_from_slice(&0u32.to_be_bytes()); // pre_defined
        b.extend_from_slice(b"vide");
        b.extend_from_slice(&[0u8; 12]); // reserved
        b.extend_from_slice(b"VideoHandler\0");
    });
}

#[allow(clippy::too_many_arguments)]
fn write_stbl(
    out: &mut Vec<u8>,
    width: u32,
    height: u32,
    sps: &[u8],
    pps: &[u8],
    sample_sizes: &[u32],
    sync_samples: &[u32],
    chunk_offset: u64,
    use_co64: bool,
) {
    let sample_count = sample_sizes.len() as u32;
    write_box(out, b"stbl", |b| {
        write_full_box(b, b"stsd", 0, 0, |b| {
            b.extend_from_slice(&1u32.to_be_bytes()); // entry_count
            write_box(b, b"avc1", |b| {
                b.extend_from_slice(&[0u8; 6]); // reserved
                b.extend_from_slice(&1u16.to_be_bytes()); // data_reference_index
                b.extend_from_slice(&[0u8; 16]); // pre_defined + reserved
                b.extend_from_slice(&(width as u16).to_be_bytes());
                b.extend_from_slice(&(height as u16).to_be_bytes());
                b.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // 72 dpi horizontal
                b.extend_from_slice(&0x0048_0000u32.to_be_bytes()); // 72 dpi vertical
                b.extend_from_slice(&0u32.to_be_bytes()); // reserved
                b.extend_from_slice(&1u16.to_be_bytes()); // frame_count
                b.extend_from_slice(&[0u8; 32]); // compressorname
                b.extend_from_slice(&0x0018u16.to_be_bytes()); // depth = 24
                b.extend_from_slice(&0xFFFFu16.to_be_bytes()); // pre_defined = -1
                write_box(b, b"avcC", |b| {
                    b.push(1); // configurationVersion
                    b.push(sps[1]); // AVCProfileIndication
                    b.push(sps[2]); // profile_compatibility
                    b.push(sps[3]); // AVCLevelIndication
                    b.push(0xFF); // 4-byte NAL length (0xFC | 3)
                    b.push(0xE1); // 1 SPS (0xE0 | 1)
                    b.extend_from_slice(&(sps.len() as u16).to_be_bytes());
                    b.extend_from_slice(sps);
                    b.push(1); // 1 PPS
                    b.extend_from_slice(&(pps.len() as u16).to_be_bytes());
                    b.extend_from_slice(pps);
                });
            });
        });
        write_full_box(b, b"stts", 0, 0, |b| {
            b.extend_from_slice(&1u32.to_be_bytes()); // entry_count
            b.extend_from_slice(&sample_count.to_be_bytes());
            b.extend_from_slice(&SAMPLE_DELTA.to_be_bytes());
        });
        if !sync_samples.is_empty() {
            write_full_box(b, b"stss", 0, 0, |b| {
                b.extend_from_slice(&(sync_samples.len() as u32).to_be_bytes());
                for &idx in sync_samples {
                    b.extend_from_slice(&idx.to_be_bytes());
                }
            });
        }
        write_full_box(b, b"stsc", 0, 0, |b| {
            b.extend_from_slice(&1u32.to_be_bytes()); // entry_count
            b.extend_from_slice(&1u32.to_be_bytes()); // first_chunk
            b.extend_from_slice(&sample_count.to_be_bytes()); // samples_per_chunk
            b.extend_from_slice(&1u32.to_be_bytes()); // sample_description_index
        });
        write_full_box(b, b"stsz", 0, 0, |b| {
            b.extend_from_slice(&0u32.to_be_bytes()); // variable sample sizes
            b.extend_from_slice(&sample_count.to_be_bytes());
            for &size in sample_sizes {
                b.extend_from_slice(&size.to_be_bytes());
            }
        });
        if use_co64 {
            write_full_box(b, b"co64", 0, 0, |b| {
                b.extend_from_slice(&1u32.to_be_bytes());
                b.extend_from_slice(&chunk_offset.to_be_bytes());
            });
        } else {
            write_full_box(b, b"stco", 0, 0, |b| {
                b.extend_from_slice(&1u32.to_be_bytes());
                b.extend_from_slice(&(chunk_offset as u32).to_be_bytes());
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top_level_boxes(data: &[u8]) -> Vec<([u8; 4], usize, &[u8])> {
        let mut out = Vec::new();
        let mut pos = 0;
        while pos + 8 <= data.len() {
            let size = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
            let kind: [u8; 4] = data[pos + 4..pos + 8].try_into().unwrap();
            assert!(size >= 8 && pos + size <= data.len(), "bad box size {size} at {pos}");
            out.push((kind, pos, &data[pos + 8..pos + size]));
            pos += size;
        }
        assert_eq!(pos, data.len());
        out
    }

    fn find_box<'a>(mut data: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
        for (depth, target) in path.iter().enumerate() {
            let found = top_level_boxes(data).into_iter().find(|(k, _, _)| k == *target)?;
            if depth + 1 == path.len() {
                return Some(found.2);
            }
            data = found.2;
        }
        None
    }

    #[test]
    fn muxes_faststart_mp4_with_valid_avcc_stss_and_stco() {
        let sps = [0x67u8, 0x4d, 0x00, 0x28, 0xab, 0xcd];
        let pps = [0x68u8, 0xee, 0x3c, 0x80];
        let idr = [0x65u8, 0x88, 0x84, 0x21, 0xaa];
        let p_frame = [0x41u8, 0x9a, 0x11];

        let mut f0 = Vec::new();
        f0.extend_from_slice(&[0, 0, 0, 1, 0x09, 0xf0]); // AUD (stripped)
        f0.extend_from_slice(&[0, 0, 0, 1]);
        f0.extend_from_slice(&sps);
        f0.extend_from_slice(&[0, 0, 1]); // 3-byte start code
        f0.extend_from_slice(&pps);
        f0.extend_from_slice(&[0, 0, 0, 1, 0x0c, 0x80]); // filler (stripped)
        f0.extend_from_slice(&[0, 0, 0, 1]);
        f0.extend_from_slice(&idr);

        let mut f1 = Vec::new();
        f1.extend_from_slice(&[0, 0, 1]);
        f1.extend_from_slice(&p_frame);

        let mut f2 = Vec::new();
        f2.extend_from_slice(&[0, 0, 0, 1]);
        f2.extend_from_slice(&idr);

        let mp4 = mux_h264_mp4(&[f0, f1, f2], 1920, 1080, 60).unwrap();
        let boxes = top_level_boxes(&mp4);
        let kinds: Vec<[u8; 4]> = boxes.iter().map(|b| b.0).collect();
        assert_eq!(kinds, vec![*b"ftyp", *b"moov", *b"mdat"]);

        let moov = boxes[1].2;
        let mdat_payload_offset = boxes[2].1 + 8;

        let stbl = find_box(moov, &[b"trak", b"mdia", b"minf", b"stbl"]).unwrap();
        let stsd = find_box(stbl, &[b"stsd"]).unwrap();
        // Skip version/flags (4) + entry_count (4) to reach avc1 box.
        let avc1 = find_box(&stsd[8..], &[b"avc1"]).unwrap();
        // Skip fixed 78-byte VisualSampleEntry header to reach avcC.
        let avcc = find_box(&avc1[78..], &[b"avcC"]).unwrap();
        assert_eq!(&avcc[0..6], &[1, 0x4d, 0x00, 0x28, 0xFF, 0xE1]);
        let sps_len = u16::from_be_bytes([avcc[6], avcc[7]]) as usize;
        assert_eq!(&avcc[8..8 + sps_len], &sps);
        assert_eq!(avcc[8 + sps_len], 1);
        let pps_len = u16::from_be_bytes([avcc[9 + sps_len], avcc[10 + sps_len]]) as usize;
        assert_eq!(&avcc[11 + sps_len..11 + sps_len + pps_len], &pps);

        let stss = find_box(stbl, &[b"stss"]).unwrap();
        assert_eq!(u32::from_be_bytes(stss[4..8].try_into().unwrap()), 2);
        assert_eq!(u32::from_be_bytes(stss[8..12].try_into().unwrap()), 1);
        assert_eq!(u32::from_be_bytes(stss[12..16].try_into().unwrap()), 3);

        let stsz = find_box(stbl, &[b"stsz"]).unwrap();
        assert_eq!(u32::from_be_bytes(stsz[8..12].try_into().unwrap()), 3);
        let s0 = u32::from_be_bytes(stsz[12..16].try_into().unwrap()) as usize;
        let s1 = u32::from_be_bytes(stsz[16..20].try_into().unwrap()) as usize;
        let s2 = u32::from_be_bytes(stsz[20..24].try_into().unwrap()) as usize;
        assert_eq!(s0, 4 + idr.len());
        assert_eq!(s1, 4 + p_frame.len());
        assert_eq!(s2, 4 + idr.len());

        let stco = find_box(stbl, &[b"stco"]).unwrap();
        let offset = u32::from_be_bytes(stco[8..12].try_into().unwrap()) as usize;
        assert_eq!(offset, mdat_payload_offset);
        assert_eq!(u32::from_be_bytes(mp4[offset..offset + 4].try_into().unwrap()) as usize, idr.len());
        assert_eq!(&mp4[offset + 4..offset + 4 + idr.len()], &idr);
        let p_off = offset + s0;
        assert_eq!(u32::from_be_bytes(mp4[p_off..p_off + 4].try_into().unwrap()) as usize, p_frame.len());
        assert_eq!(&mp4[p_off + 4..p_off + 4 + p_frame.len()], &p_frame);
    }

    #[test]
    fn rejects_empty_and_missing_parameter_sets() {
        let empty: &[&[u8]] = &[];
        assert!(mux_h264_mp4(empty, 640, 360, 30).is_err());
        assert!(mux_h264_mp4(&[[0u8, 0, 0, 1, 0x65, 1, 2]], 640, 360, 30).is_err());
        assert!(mux_h264_mp4(&[[0u8, 0, 0, 1, 0x67, 0x42, 0x00, 0x1f]], 0, 360, 30).is_err());
        assert!(mux_h264_mp4(&[[0u8, 0, 0, 1, 0x67, 0x42, 0x00, 0x1f]], 640, 360, 0).is_err());
    }
}

//! 元のJPEGがメタデータ削除の条件を満たすか判定する。

/// 画像を構成するマーカーと、標準の密度指定でサムネイルなしのJFIFヘッダーだけを許可する。
/// APP/COMはスキャン間にも置けるため、プログレッシブJPEGもEOIまで走査する。
pub(crate) fn already_stripped(data: &[u8]) -> bool {
    let Some(mut rest) = data.strip_prefix(&[0xff, 0xd8]) else {
        return false;
    };
    let mut in_scan = false;
    let mut saw_scan = false;
    let mut saw_jfif = false;

    while !rest.is_empty() {
        if in_scan {
            let Some(marker_start) = rest.iter().position(|&byte| byte == 0xff) else {
                return false;
            };
            rest = &rest[marker_start..];
        }

        let fill = rest.iter().take_while(|&&byte| byte == 0xff).count();
        if fill == 0 {
            return false;
        }
        let Some((&marker, after_marker)) = rest[fill..].split_first() else {
            return false;
        };
        rest = after_marker;

        match marker {
            // 圧縮データ内のFFエスケープとリスタートマーカー。
            0x00 | 0xd0..=0xd7 if in_scan => continue,
            // EOIに続くデータも元ファイルに残さない。
            0xd9 => return saw_scan && rest.is_empty(),
            _ => {}
        }

        let Some(length_bytes) = rest.first_chunk::<2>() else {
            return false;
        };
        let length = usize::from(u16::from_be_bytes(*length_bytes));
        let Some(payload) = rest.get(2..length) else {
            return false;
        };
        rest = &rest[length..];
        in_scan = marker == 0xda;
        saw_scan |= in_scan;

        match marker {
            // SOF0/1/2、DHT、SOS、DQT、DRI。既知の画像構造のみ許可する。
            0xc0..=0xc2 | 0xc4 | 0xda | 0xdb | 0xdd => {}
            0xe0 if !saw_scan
                && !saw_jfif
                && payload.len() == 14
                && payload.starts_with(b"JFIF\0")
                && payload[7..] == [0, 0, 1, 0, 1, 0, 0] =>
            {
                saw_jfif = true;
            }
            _ => return false,
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::already_stripped;

    #[test]
    fn checks_every_scan_and_rejects_metadata_and_trailing_bytes() {
        // 2個のSOSと、エスケープされたFF、リスタート、マーカーのFF埋め。
        let scans = [
            0xff, 0xd8, 0xff, 0xda, 0, 2, 1, 0xff, 0, 0xff, 0xd0, 0xff, 0xff, 0xda, 0, 2, 2, 0xff,
            0xd9,
        ];
        assert!(already_stripped(&scans));
        for metadata in [0xe0, 0xe1, 0xe2, 0xed, 0xef, 0xfe] {
            let segment = [0xff, metadata, 0, 5, 1, 2, 3];
            for offset in [2, 11] {
                let mut with_metadata = scans.to_vec();
                with_metadata.splice(offset..offset, segment);
                assert!(!already_stripped(&with_metadata));
            }
        }
        assert!(!already_stripped(&scans[..scans.len() - 1]));
        assert!(!already_stripped(&[&scans[..], b"extra"].concat()));
        assert!(!already_stripped(&[0xff, 0xd8, 0xff, 0xe1, 0, 1]));
    }

    #[test]
    fn accepts_plain_jfif_and_rejects_jfif_thumbnail_or_density_metadata() {
        let plain = b"\xff\xd8\xff\xe0\x00\x10JFIF\0\x01\x02\x00\x00\x01\x00\x01\x00\x00\xff\xda\x00\x02\x00\xff\xd9";
        assert!(already_stripped(plain));
        let mut with_thumbnail = plain.to_vec();
        with_thumbnail[18] = 1;
        with_thumbnail[19] = 1;
        assert!(!already_stripped(&with_thumbnail));
        let mut with_density = plain.to_vec();
        with_density[15] = 72;
        with_density[17] = 72;
        with_density[13] = 1;
        assert!(!already_stripped(&with_density));
    }
}

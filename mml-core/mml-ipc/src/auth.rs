//! 游戏连接握手：挑战应答
//!
//! 启动器给每条连接现生成一个挑战串下发，游戏用启动参数里的密钥对它算 HMAC-SHA256，
//! 把不可逆的结果发回；启动器用同一份密钥再算一遍比对。密钥不过网，挑战串每次都换，
//! 抓到的应答换一条连接就用不了。

use mml_base::hash_helper::gen_hmac_sha256;
use uuid::Uuid;

/// 生成本次连接的挑战串
///
/// # 返回值
///
/// 32 位小写十六进制串，取自随机 UUID，每次调用都不同
pub(crate) fn new_nonce() -> String {
    Uuid::new_v4().simple().to_string()
}

/// 计算挑战应答
///
/// - `key`: 启动时随启动参数下发给游戏的验证密钥
/// - `nonce`: 本次连接的挑战串
///
/// # 返回值
///
/// 64 位小写十六进制串；结果不可反推密钥
pub(crate) fn proof(key: &str, nonce: &str) -> String {
    gen_hmac_sha256(key, nonce)
}

/// 常量时间比较两个应答串
///
/// - `expected`: 启动器自己算出的应答
/// - `got`: 游戏发回的应答
///
/// # 返回值
///
/// 完全一致返回 `true`；长度不同或任一字节不同返回 `false`
pub(crate) fn verify(expected: &str, got: &str) -> bool {
    let (expected, got) = (expected.as_bytes(), got.as_bytes());
    if expected.len() != got.len() {
        return false;
    }
    // 逐字节异或累积后再判零，不做提前返回，避免按响应时间逐位试出应答
    expected
        .iter()
        .zip(got)
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 挑战串每次都换，长度固定且只含十六进制字符
    #[test]
    fn test_new_nonce_unique() {
        let a = new_nonce();
        let b = new_nonce();
        assert_ne!(a, b);
        assert_eq!(a.len(), 32);
        assert!(
            a.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
    }

    /// 同一密钥与挑战串得到同一应答，换密钥或换挑战串都不同
    #[test]
    fn test_proof_depends_on_key_and_nonce() {
        let base = proof("key", "nonce");
        assert_eq!(base.len(), 64);
        assert_eq!(base, proof("key", "nonce"));
        assert_ne!(base, proof("key2", "nonce"));
        assert_ne!(base, proof("key", "nonce2"));
    }

    /// 与 Java 端 HmacSHA256 的实测值一致：两边实现不同，算出来必须逐字符相同
    #[test]
    fn test_proof_matches_java() {
        assert_eq!(
            proof("secret", "nonce"),
            "042df25f9d1981866dfcab8bce6f4e3721168616b0a02d94a879c29e9f710b58"
        );
        assert_eq!(
            proof("c0ffee", "0123456789abcdef0123456789abcdef"),
            "ad38d1b1ee0fc1fa1edd6234f49f272265174c17ef4b8faf857d192205b1d93c"
        );
    }

    /// 应答比较按字节全等，长度不同直接不通过
    #[test]
    fn test_verify() {
        let expected = proof("key", "nonce");
        assert!(verify(&expected, &expected));
        assert!(!verify(&expected, ""));
        assert!(!verify(&expected, &expected[..63]));
        // 只差最后一个字符也要判出来
        let mut last = expected[..63].to_string();
        last.push(if expected.ends_with('0') { '1' } else { '0' });
        assert!(!verify(&expected, &last));
    }
}

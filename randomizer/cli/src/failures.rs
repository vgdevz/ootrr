use ootrr_core::error::{Error, Res};

pub fn none(n: usize, what: &str) -> Res<()> {
    if n == 0 {
        Ok(())
    } else {
        Err(Error::Msg(format!("{n} {what}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_with_no_failures_is_ok() {
        assert!(none(0, "files failed the check").is_ok());
    }

    #[test]
    fn a_report_with_failures_is_an_error_that_names_the_count() {
        let one: String = none(1, "files failed the check").unwrap_err().to_string();
        assert!(one.contains("1 files failed the check"), "{one}");
        let many: String = none(37, "presets could not be exported").unwrap_err().to_string();
        assert!(many.contains("37 presets could not be exported"), "{many}");
    }
}

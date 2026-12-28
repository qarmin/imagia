//! Work limits: everything whose size grows with the input (flattened points, dashes, outline points) is charged here
//! before it is allocated, so that hostile files end in an error and not in an out-of-memory kill or a timeout.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LimitError {
    pub what: &'static str,
    pub limit: u64,
}

/// Points of one operation (one fill or stroke).
const POINTS_PER_OPERATION: usize = 1 << 23;
/// Points of a whole picture.
const POINTS_PER_PICTURE: usize = 1 << 26;
/// Kernel values times pixels of all convolutions of a picture, a few seconds of work.
const CONVOLUTION_STEPS_PER_PICTURE: u64 = 1 << 34;

#[derive(Debug, Clone)]
pub struct Budget {
    picture_left: usize,
    operation_used: usize,
    convolution_left: u64,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            picture_left: POINTS_PER_PICTURE,
            operation_used: 0,
            convolution_left: CONVOLUTION_STEPS_PER_PICTURE,
        }
    }
}

impl Budget {
    pub fn begin_operation(&mut self) {
        self.operation_used = 0;
    }

    pub fn spend_convolution(&mut self, steps: u64) -> Result<(), LimitError> {
        self.convolution_left = self.convolution_left.checked_sub(steps).ok_or(LimitError {
            what: "svg convolution steps of the picture",
            limit: CONVOLUTION_STEPS_PER_PICTURE,
        })?;
        Ok(())
    }

    pub fn spend(&mut self, points: usize) -> Result<(), LimitError> {
        self.operation_used = self.operation_used.saturating_add(points);
        if self.operation_used > POINTS_PER_OPERATION {
            return Err(LimitError {
                what: "svg points of one shape",
                limit: POINTS_PER_OPERATION as u64,
            });
        }
        self.picture_left = self.picture_left.checked_sub(points).ok_or(LimitError {
            what: "svg points of the picture",
            limit: POINTS_PER_PICTURE as u64,
        })?;
        Ok(())
    }
}

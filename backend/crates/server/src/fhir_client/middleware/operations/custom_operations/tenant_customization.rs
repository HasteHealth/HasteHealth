use crate::fhir_client::{
    middleware::{Backend, operations::ServerOperationContext},
    version_agnostic_to_resource,
};
use base64::{
    Engine as _,
    engine::general_purpose::{self, STANDARD},
};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::shared::{HasteHealthTenantBranding, HasteHealthTenantCustomization};
use haste_fhir_model::shared::generated::resources::Binary;
use haste_fhir_model::terminology::IssueType;
use haste_fhir_model::types::{FHIRBase64Binary, FHIRCode, FHIRString};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::OperationExecutor;
use haste_jwt::{ProjectId, TenantId, UserRole};
use haste_repository::{admin::TenantModelAdmin, types::tenant::CreateTenant};
use std::io::Cursor;

const LOGO_SIZE: u32 = 150;

/// The largest logo accepted, per side. The logo is resized to `LOGO_SIZE`
/// anyway, and the decoder allocates width x height x 4 bytes before anything
/// is checked, so a small file declaring a huge canvas is otherwise a cheap
/// way to make the server allocate hundreds of megabytes per request.
const MAX_LOGO_DIMENSION: u32 = 2048;

fn invalid(message: impl Into<String>) -> OperationOutcomeError {
    OperationOutcomeError::fatal(IssueType::invalid(), message.into())
}

/// Decodes a PNG logo, requires it be square, and resizes it to `LOGO_SIZE`x`LOGO_SIZE`.
fn process_png_logo(decoded: &[u8]) -> Result<Vec<u8>, OperationOutcomeError> {
    let mut reader = image::ImageReader::with_format(Cursor::new(decoded), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_LOGO_DIMENSION);
    limits.max_image_height = Some(MAX_LOGO_DIMENSION);
    reader.limits(limits);

    let decoded_image = reader.decode().map_err(|_| {
        invalid(format!(
            "Logo must be a valid PNG image of at most {MAX_LOGO_DIMENSION}x{MAX_LOGO_DIMENSION} pixels."
        ))
    })?;

    if decoded_image.width() != decoded_image.height() {
        return Err(invalid(format!(
            "Logo dimensions must be square (equal width and height). The uploaded image is \
             {}x{} pixels.",
            decoded_image.width(),
            decoded_image.height()
        )));
    }

    let resized =
        decoded_image.resize_exact(LOGO_SIZE, LOGO_SIZE, image::imageops::FilterType::Lanczos3);

    let mut png_bytes = Cursor::new(Vec::new());
    resized
        .write_to(&mut png_bytes, image::ImageFormat::Png)
        .map_err(|_| {
            OperationOutcomeError::fatal(
                IssueType::exception(),
                "Failed to encode the resized logo image.".to_string(),
            )
        })?;

    Ok(png_bytes.into_inner())
}

pub fn tenant_customization_op<B: Backend>() -> OperationExecutor<
    ServerOperationContext<B>,
    HasteHealthTenantCustomization::Input,
    HasteHealthTenantCustomization::Output,
> {
    OperationExecutor::new(
        &HasteHealthTenantCustomization::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             tenant: TenantId,
             _project: ProjectId,
             _request: &InvocationRequest,
             input: HasteHealthTenantCustomization::Input| {
                Box::pin(async move {
                    // Allow only owners to customize the tenant.
                    if context.ctx.user.claims.user_role != UserRole::Owner {
                        return Err(OperationOutcomeError::error(
                            IssueType::forbidden(),
                            "Only owners can customize the tenant.".to_string(),
                        ));
                    }

                    let Some(mut current) = TenantModelAdmin::<CreateTenant, _, _, _, _>::read(
                        context.state.repo.as_ref(),
                        &TenantId::System,
                        &tenant.as_ref().to_string(),
                    )
                    .await?
                    else {
                        return Err(OperationOutcomeError::fatal(
                            IssueType::not_found(),
                            "Tenant not found.".to_string(),
                        ));
                    };

                    // Absence of `name`/`logo` clears the existing value; callers that want to
                    // preserve the current value must resend it.
                    current.display_name = input.name.and_then(|n| n.value);

                    match input.logo {
                        Some(logo) => {
                            // The input is read as a Binary, so only that is here.
                            let logo = Binary::try_from(logo)
                                .map_err(|_| invalid("Logo must be a Binary."))?;
                            let encoded = logo
                                .data
                                .as_ref()
                                .and_then(|data| data.value.as_deref())
                                .ok_or_else(|| invalid("Logo must include base64-encoded data."))?;

                            logo.contentType
                                .value
                                .as_deref()
                                .filter(|c| c.eq_ignore_ascii_case("image/png"))
                                .ok_or_else(|| {
                                    invalid(
                                        "Logo must be a PNG image (content type \
                                         image/png).",
                                    )
                                })?;

                            let decoded = STANDARD
                                .decode(encoded.as_bytes())
                                .map_err(|_| invalid("Logo data is not valid base64."))?;

                            current.logo_data = Some(process_png_logo(&decoded)?);
                            current.logo_content_type = Some("image/png".to_string());
                        }
                        None => {
                            current.logo_data = None;
                            current.logo_content_type = None;
                        }
                    }

                    TenantModelAdmin::update(
                        context.state.repo.as_ref(),
                        &TenantId::System,
                        current,
                    )
                    .await?;

                    Ok(HasteHealthTenantCustomization::Output {})
                })
            },
        ),
    )
}

pub fn tenant_branding_op<B: Backend>() -> OperationExecutor<
    ServerOperationContext<B>,
    HasteHealthTenantBranding::Input,
    HasteHealthTenantBranding::Output,
> {
    OperationExecutor::new(
        &HasteHealthTenantBranding::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             tenant: TenantId,
             _project: ProjectId,
             _request: &InvocationRequest,
             _input: HasteHealthTenantBranding::Input| {
                Box::pin(async move {
                    let Some(current) = TenantModelAdmin::<CreateTenant, _, _, _, _>::read(
                        context.state.repo.as_ref(),
                        &TenantId::System,
                        &tenant.as_ref().to_string(),
                    )
                    .await?
                    else {
                        return Err(OperationOutcomeError::fatal(
                            IssueType::not_found(),
                            "Tenant not found.".to_string(),
                        ));
                    };

                    let name = current.display_name.map(|value| FHIRString {
                        value: Some(value),
                        ..Default::default()
                    });

                    let logo = current
                        .logo_content_type
                        .map(|content_type| {
                            version_agnostic_to_resource(
                                context.ctx.fhir_version.release(),
                                Binary {
                                    contentType: Box::new(FHIRCode {
                                        value: Some(content_type),
                                        ..Default::default()
                                    }),
                                    data: current.logo_data.as_ref().map(|data| {
                                        Box::new(FHIRBase64Binary {
                                            value: Some(general_purpose::STANDARD.encode(data)),
                                            ..Default::default()
                                        })
                                    }),
                                    ..Default::default()
                                },
                            )
                        })
                        .transpose()?;

                    Ok(HasteHealthTenantBranding::Output { name, logo })
                })
            },
        ),
    )
}

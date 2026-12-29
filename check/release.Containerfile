FROM docker.io/library/rust:1.100.0-bookworm@sha256:30a9c647e188457aac6e0bd3f9d73ae725dc3f36e57a2808ba3dde653c7c6db8
RUN apt-get update && apt-get install -y --no-install-recommends \
      cmake jq libasound2-dev libfontconfig-dev libfreetype-dev libvulkan-dev libwayland-dev \
      libxcb1-dev libxkbcommon-dev patch xz-utils
RUN v=1.4.341.1 && curl -fsSL -o sdk.tar.xz https://sdk.lunarg.com/sdk/download/$v/linux/vulkansdk-linux-x86_64-$v.tar.xz \
 && echo "3bf0f762afb6c79bc6a9d9fb5998745ccff928800a29619b501ed9de7fd9789b  sdk.tar.xz" | sha256sum -c - \
 && mkdir /sdk && tar -xJf sdk.tar.xz -C /sdk --strip-components=2 $v/x86_64/include $v/x86_64/share $v/x86_64/bin/glslc \
 && rm sdk.tar.xz
ENV VULKAN_SDK=/sdk CMAKE_PREFIX_PATH=/sdk PATH=/sdk/bin:/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

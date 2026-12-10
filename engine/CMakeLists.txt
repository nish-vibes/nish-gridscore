cmake_minimum_required(VERSION 3.22)

# Static C runtime on Windows, so the engine runs without the Visual C++ redistributable.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")

project(GridScoreEngine VERSION 0.0.1 LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

option(GRIDSCORE_ASIO "Build with ASIO support (needs the ASIO SDK; see engine/README.md)" OFF)
set(GRIDSCORE_ASIO_SDK_DIR "" CACHE PATH "ASIO SDK folder (the one that holds common/iasiodrv.h)")
set(GRIDSCORE_JUCE_DIR "" CACHE PATH "Use this JUCE checkout instead of downloading JUCE")
option(GRIDSCORE_NO_LINUX_AUDIO "Linux only: build without ALSA and JACK (for compile checks)" OFF)

# The protocol self-test needs no JUCE.
enable_testing()
add_executable(gridscore-protocol-test src/ipc/self_test.cpp)
add_test(NAME protocol COMMAND gridscore-protocol-test)

if(GRIDSCORE_JUCE_DIR)
  add_subdirectory(${GRIDSCORE_JUCE_DIR} juce)
else()
  include(FetchContent)
  FetchContent_Declare(juce
    GIT_REPOSITORY https://github.com/juce-framework/JUCE.git
    GIT_TAG 8.0.15
    GIT_SHALLOW TRUE)
  FetchContent_MakeAvailable(juce)
endif()

juce_add_console_app(gridscore-engine PRODUCT_NAME "gridscore-engine")
target_sources(gridscore-engine PRIVATE src/main.cpp)
target_include_directories(gridscore-engine PRIVATE src)

target_compile_definitions(gridscore-engine PRIVATE
  JUCE_WEB_BROWSER=0
  JUCE_USE_CURL=0
  JUCE_DISPLAY_SPLASH_SCREEN=0
  JUCE_WASAPI=1
  JUCE_DIRECTSOUND=0)

if(GRIDSCORE_ASIO)
  if(NOT EXISTS "${GRIDSCORE_ASIO_SDK_DIR}/common/iasiodrv.h")
    message(FATAL_ERROR "GRIDSCORE_ASIO is on but GRIDSCORE_ASIO_SDK_DIR does not hold common/iasiodrv.h")
  endif()
  target_compile_definitions(gridscore-engine PRIVATE JUCE_ASIO=1)
  target_include_directories(gridscore-engine PRIVATE "${GRIDSCORE_ASIO_SDK_DIR}/common")
endif()

if(GRIDSCORE_NO_LINUX_AUDIO)
  target_compile_definitions(gridscore-engine PRIVATE JUCE_ALSA=0 JUCE_JACK=0)
endif()

target_link_libraries(gridscore-engine PRIVATE
  juce::juce_audio_devices
  juce::juce_audio_basics
  juce::juce_events
  juce::juce_core
  juce::juce_recommended_config_flags
  juce::juce_recommended_warning_flags)

# Offline player test: renders audio by calling the callback directly (no audio device needed).
juce_add_console_app(gridscore-player-test PRODUCT_NAME "gridscore-player-test")
target_sources(gridscore-player-test PRIVATE src/audio/player_test.cpp)
target_include_directories(gridscore-player-test PRIVATE src)
target_compile_definitions(gridscore-player-test PRIVATE JUCE_WEB_BROWSER=0 JUCE_USE_CURL=0 JUCE_DISPLAY_SPLASH_SCREEN=0)
if(GRIDSCORE_NO_LINUX_AUDIO)
  target_compile_definitions(gridscore-player-test PRIVATE JUCE_ALSA=0 JUCE_JACK=0)
endif()
target_link_libraries(gridscore-player-test PRIVATE
  juce::juce_audio_devices juce::juce_audio_basics juce::juce_events juce::juce_core
  juce::juce_recommended_config_flags)
add_test(NAME player COMMAND gridscore-player-test)

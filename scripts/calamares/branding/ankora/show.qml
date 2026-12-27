import QtQuick 2.0
import calamares.slideshow 1.0

Presentation {
    id: presentation

    function nextSlide() {
        presentation.goToNextSlide();
    }

    Timer {
        id: advanceTimer
        interval: 9000
        running: presentation.activatedInCalamares
        repeat: true
        onTriggered: nextSlide()
    }

    // Slayt 1: Ankora Linux 5.2.0 (Spark)
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#090d16"

            Image {
                anchors.fill: parent
                source: "slide-1.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.42
            }

            Rectangle {
                anchors.fill: parent
                color: "#b80b1120"
            }

            Column {
                anchors.centerIn: parent
                width: parent.width * 0.80
                spacing: 16

                Image {
                    source: "logo.png"
                    width: 68
                    height: 68
                    fillMode: Image.PreserveAspectFit
                    anchors.horizontalCenter: parent.horizontalCenter
                }

                Text {
                    text: "Ankora Linux 5.2.0 (Spark)"
                    color: "#f8fafc"
                    font.pixelSize: 28
                    font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Ankora Linux kuruluyor. Kurulum bitince masaüstünüz kullanıma hazır olacak."
                    color: "#cbd5e1"
                    font.pixelSize: 15
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }

    // Slayt 2: AyazDE, KDE Plasma 6 ve Xfce
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#090d16"

            Image {
                anchors.fill: parent
                source: "slide-2.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.45
            }

            Rectangle {
                anchors.fill: parent
                color: "#b80b1120"
            }

            Column {
                anchors.centerIn: parent
                width: parent.width * 0.80
                spacing: 16

                Text {
                    text: "Üç masaüstü, tek sistem"
                    color: "#60a5fa"
                    font.pixelSize: 26
                    font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "AyazDE, KDE Plasma 6 ve Xfce oturumlarından bilgisayarınıza uygun olanı seçin."
                    color: "#e2e8f0"
                    font.pixelSize: 15
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }

    // Slayt 3: Ankora AI
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#090d16"

            Image {
                anchors.fill: parent
                source: "slide-3.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.45
            }

            Rectangle {
                anchors.fill: parent
                color: "#b80b1120"
            }

            Column {
                anchors.centerIn: parent
                width: parent.width * 0.80
                spacing: 16

                Text {
                    text: "Ankora AI masaüstünde"
                    color: "#60a5fa"
                    font.pixelSize: 26
                    font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Görev çubuğundan açılan Ankora AI ile sistem ayarlarını yapın, uygulama kurun ve teknik sorularınızı yanıtlayın."
                    color: "#e2e8f0"
                    font.pixelSize: 15
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }

    // Slayt 4: Öğrenci, Geliştirici ve Akıllı Tahta Profilleri
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#090d16"

            Image {
                anchors.fill: parent
                source: "slide-4.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.45
            }

            Rectangle {
                anchors.fill: parent
                color: "#b80b1120"
            }

            Column {
                anchors.centerIn: parent
                width: parent.width * 0.80
                spacing: 16

                Text {
                    text: "Okul, geliştirme ve günlük kullanım"
                    color: "#60a5fa"
                    font.pixelSize: 26
                    font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Fatih Kalem, akıllı tahta dokunmatik desteği, Yazılım Merkezi ve Flathub kurulumla birlikte gelir."
                    color: "#e2e8f0"
                    font.pixelSize: 15
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }

    // Slayt 5: Gizlilik ve Hız
    Slide {
        Rectangle {
            anchors.fill: parent
            color: "#090d16"

            Image {
                anchors.fill: parent
                source: "slide-5.jpg"
                fillMode: Image.PreserveAspectCrop
                opacity: 0.45
            }

            Rectangle {
                anchors.fill: parent
                color: "#b80b1120"
            }

            Column {
                anchors.centerIn: parent
                width: parent.width * 0.80
                spacing: 16

                Text {
                    text: "Gizlilik, sadelik ve hız"
                    color: "#60a5fa"
                    font.pixelSize: 26
                    font.weight: Font.DemiBold
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }

                Text {
                    text: "Debian 13 ve systemd tabanı, ZRAM bellek yönetimi ve telemetrisiz kurulum sayesinde eski bilgisayarlarda bile hızlı açılır."
                    color: "#e2e8f0"
                    font.pixelSize: 15
                    wrapMode: Text.WordWrap
                    horizontalAlignment: Text.AlignHCenter
                    width: parent.width
                }
            }
        }
    }
}

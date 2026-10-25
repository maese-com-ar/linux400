*> Generated paragraphs; main flow must return before this COPY.
BPST-CHECK.
    MOVE 0 TO BPST-STATUS
    IF BPST-SCHEMA NOT = BPST-EXPECTED-SCHEMA
        MOVE 5 TO BPST-STATUS
    END-IF.
BPST-INIT.
    MOVE LOW-VALUES TO BPST-RECORD
    MOVE BPST-EXPECTED-SCHEMA TO BPST-SCHEMA
    MOVE 0 TO BPST-STATUS BPST-LENGTH
    MOVE LOW-VALUES TO BPST-VALUE.
BPST-GET-P0.
    PERFORM BPST-CHECK
    IF BPST-STATUS = 0
        COMPUTE BPST-LENGTH =
            FUNCTION ORD(BPST-F-P0-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BPST-F-P0-LEN-HI) - 1)
        END-COMPUTE
        IF BPST-LENGTH > BPST-F-P0-WIDTH
            MOVE 5 TO BPST-STATUS
        ELSE
            PERFORM VARYING BPST-INDEX FROM 1 BY 1
                UNTIL BPST-INDEX > BPST-F-P0-WIDTH
                    OR BPST-STATUS NOT = 0
                COMPUTE BPST-OCTET =
                    FUNCTION ORD(BPST-F-P0-TEXT(BPST-INDEX:1)) - 1
                END-COMPUTE
                IF BPST-INDEX <= BPST-LENGTH
                    IF BPST-OCTET < 32 OR BPST-OCTET > 126
                        MOVE 5 TO BPST-STATUS
                    END-IF
                ELSE
                    IF BPST-OCTET NOT = 0
                        MOVE 5 TO BPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BPST-STATUS = 0
                MOVE LOW-VALUES TO BPST-VALUE
                IF BPST-LENGTH > 0
                    MOVE BPST-F-P0-TEXT(1:BPST-LENGTH)
                        TO BPST-VALUE(1:BPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BPST-SET-P0.
    PERFORM BPST-CHECK
    IF BPST-STATUS = 0
        IF BPST-LENGTH > BPST-F-P0-WIDTH
            MOVE 4 TO BPST-STATUS
        ELSE
            PERFORM VARYING BPST-INDEX FROM 1 BY 1
                UNTIL BPST-INDEX > BPST-LENGTH
                    OR BPST-STATUS NOT = 0
                COMPUTE BPST-OCTET =
                    FUNCTION ORD(BPST-VALUE(BPST-INDEX:1)) - 1
                END-COMPUTE
                IF BPST-OCTET < 32 OR BPST-OCTET > 126
                    MOVE 5 TO BPST-STATUS
                END-IF
            END-PERFORM
            IF BPST-STATUS = 0
                MOVE LOW-VALUES TO BPST-F-P0-TEXT
                IF BPST-LENGTH > 0
                    MOVE BPST-VALUE(1:BPST-LENGTH)
                        TO BPST-F-P0-TEXT(1:BPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BPST-LENGTH, 256) + 1)
                    TO BPST-F-P0-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BPST-LENGTH / 256) + 1)
                    TO BPST-F-P0-LEN-HI
            END-IF
        END-IF
    END-IF.
BPST-GET-P1.
    PERFORM BPST-CHECK
    IF BPST-STATUS = 0
        COMPUTE BPST-LENGTH =
            FUNCTION ORD(BPST-F-P1-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BPST-F-P1-LEN-HI) - 1)
        END-COMPUTE
        IF BPST-LENGTH > BPST-F-P1-WIDTH
            MOVE 5 TO BPST-STATUS
        ELSE
            PERFORM VARYING BPST-INDEX FROM 1 BY 1
                UNTIL BPST-INDEX > BPST-F-P1-WIDTH
                    OR BPST-STATUS NOT = 0
                COMPUTE BPST-OCTET =
                    FUNCTION ORD(BPST-F-P1-TEXT(BPST-INDEX:1)) - 1
                END-COMPUTE
                IF BPST-INDEX <= BPST-LENGTH
                    IF BPST-OCTET < 32 OR BPST-OCTET > 126
                        MOVE 5 TO BPST-STATUS
                    END-IF
                ELSE
                    IF BPST-OCTET NOT = 0
                        MOVE 5 TO BPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BPST-STATUS = 0
                MOVE LOW-VALUES TO BPST-VALUE
                IF BPST-LENGTH > 0
                    MOVE BPST-F-P1-TEXT(1:BPST-LENGTH)
                        TO BPST-VALUE(1:BPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BPST-SET-P1.
    PERFORM BPST-CHECK
    IF BPST-STATUS = 0
        IF BPST-LENGTH > BPST-F-P1-WIDTH
            MOVE 4 TO BPST-STATUS
        ELSE
            PERFORM VARYING BPST-INDEX FROM 1 BY 1
                UNTIL BPST-INDEX > BPST-LENGTH
                    OR BPST-STATUS NOT = 0
                COMPUTE BPST-OCTET =
                    FUNCTION ORD(BPST-VALUE(BPST-INDEX:1)) - 1
                END-COMPUTE
                IF BPST-OCTET < 32 OR BPST-OCTET > 126
                    MOVE 5 TO BPST-STATUS
                END-IF
            END-PERFORM
            IF BPST-STATUS = 0
                MOVE LOW-VALUES TO BPST-F-P1-TEXT
                IF BPST-LENGTH > 0
                    MOVE BPST-VALUE(1:BPST-LENGTH)
                        TO BPST-F-P1-TEXT(1:BPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BPST-LENGTH, 256) + 1)
                    TO BPST-F-P1-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BPST-LENGTH / 256) + 1)
                    TO BPST-F-P1-LEN-HI
            END-IF
        END-IF
    END-IF.
BPST-GET-P2.
    PERFORM BPST-CHECK
    IF BPST-STATUS = 0
        COMPUTE BPST-LENGTH =
            FUNCTION ORD(BPST-F-P2-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BPST-F-P2-LEN-HI) - 1)
        END-COMPUTE
        IF BPST-LENGTH > BPST-F-P2-WIDTH
            MOVE 5 TO BPST-STATUS
        ELSE
            PERFORM VARYING BPST-INDEX FROM 1 BY 1
                UNTIL BPST-INDEX > BPST-F-P2-WIDTH
                    OR BPST-STATUS NOT = 0
                COMPUTE BPST-OCTET =
                    FUNCTION ORD(BPST-F-P2-TEXT(BPST-INDEX:1)) - 1
                END-COMPUTE
                IF BPST-INDEX <= BPST-LENGTH
                    IF BPST-OCTET < 32 OR BPST-OCTET > 126
                        MOVE 5 TO BPST-STATUS
                    END-IF
                ELSE
                    IF BPST-OCTET NOT = 0
                        MOVE 5 TO BPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BPST-STATUS = 0
                MOVE LOW-VALUES TO BPST-VALUE
                IF BPST-LENGTH > 0
                    MOVE BPST-F-P2-TEXT(1:BPST-LENGTH)
                        TO BPST-VALUE(1:BPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BPST-SET-P2.
    PERFORM BPST-CHECK
    IF BPST-STATUS = 0
        IF BPST-LENGTH > BPST-F-P2-WIDTH
            MOVE 4 TO BPST-STATUS
        ELSE
            PERFORM VARYING BPST-INDEX FROM 1 BY 1
                UNTIL BPST-INDEX > BPST-LENGTH
                    OR BPST-STATUS NOT = 0
                COMPUTE BPST-OCTET =
                    FUNCTION ORD(BPST-VALUE(BPST-INDEX:1)) - 1
                END-COMPUTE
                IF BPST-OCTET < 32 OR BPST-OCTET > 126
                    MOVE 5 TO BPST-STATUS
                END-IF
            END-PERFORM
            IF BPST-STATUS = 0
                MOVE LOW-VALUES TO BPST-F-P2-TEXT
                IF BPST-LENGTH > 0
                    MOVE BPST-VALUE(1:BPST-LENGTH)
                        TO BPST-F-P2-TEXT(1:BPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BPST-LENGTH, 256) + 1)
                    TO BPST-F-P2-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BPST-LENGTH / 256) + 1)
                    TO BPST-F-P2-LEN-HI
            END-IF
        END-IF
    END-IF.
BPST-GET-P3.
    PERFORM BPST-CHECK
    IF BPST-STATUS = 0
        COMPUTE BPST-LENGTH =
            FUNCTION ORD(BPST-F-P3-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BPST-F-P3-LEN-HI) - 1)
        END-COMPUTE
        IF BPST-LENGTH > BPST-F-P3-WIDTH
            MOVE 5 TO BPST-STATUS
        ELSE
            PERFORM VARYING BPST-INDEX FROM 1 BY 1
                UNTIL BPST-INDEX > BPST-F-P3-WIDTH
                    OR BPST-STATUS NOT = 0
                COMPUTE BPST-OCTET =
                    FUNCTION ORD(BPST-F-P3-TEXT(BPST-INDEX:1)) - 1
                END-COMPUTE
                IF BPST-INDEX <= BPST-LENGTH
                    IF BPST-OCTET < 32 OR BPST-OCTET > 126
                        MOVE 5 TO BPST-STATUS
                    END-IF
                ELSE
                    IF BPST-OCTET NOT = 0
                        MOVE 5 TO BPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BPST-STATUS = 0
                MOVE LOW-VALUES TO BPST-VALUE
                IF BPST-LENGTH > 0
                    MOVE BPST-F-P3-TEXT(1:BPST-LENGTH)
                        TO BPST-VALUE(1:BPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BPST-SET-P3.
    PERFORM BPST-CHECK
    IF BPST-STATUS = 0
        IF BPST-LENGTH > BPST-F-P3-WIDTH
            MOVE 4 TO BPST-STATUS
        ELSE
            PERFORM VARYING BPST-INDEX FROM 1 BY 1
                UNTIL BPST-INDEX > BPST-LENGTH
                    OR BPST-STATUS NOT = 0
                COMPUTE BPST-OCTET =
                    FUNCTION ORD(BPST-VALUE(BPST-INDEX:1)) - 1
                END-COMPUTE
                IF BPST-OCTET < 32 OR BPST-OCTET > 126
                    MOVE 5 TO BPST-STATUS
                END-IF
            END-PERFORM
            IF BPST-STATUS = 0
                MOVE LOW-VALUES TO BPST-F-P3-TEXT
                IF BPST-LENGTH > 0
                    MOVE BPST-VALUE(1:BPST-LENGTH)
                        TO BPST-F-P3-TEXT(1:BPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BPST-LENGTH, 256) + 1)
                    TO BPST-F-P3-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BPST-LENGTH / 256) + 1)
                    TO BPST-F-P3-LEN-HI
            END-IF
        END-IF
    END-IF.
BPST-GET-RESULT.
    PERFORM BPST-CHECK
    IF BPST-STATUS = 0
        COMPUTE BPST-LENGTH =
            FUNCTION ORD(BPST-F-RESULT-LEN-LO) - 1 +
            256 * (FUNCTION ORD(BPST-F-RESULT-LEN-HI) - 1)
        END-COMPUTE
        IF BPST-LENGTH > BPST-F-RESULT-WIDTH
            MOVE 5 TO BPST-STATUS
        ELSE
            PERFORM VARYING BPST-INDEX FROM 1 BY 1
                UNTIL BPST-INDEX > BPST-F-RESULT-WIDTH
                    OR BPST-STATUS NOT = 0
                COMPUTE BPST-OCTET =
                    FUNCTION ORD(BPST-F-RESULT-TEXT(BPST-INDEX:1)) - 1
                END-COMPUTE
                IF BPST-INDEX <= BPST-LENGTH
                    IF BPST-OCTET < 32 OR BPST-OCTET > 126
                        MOVE 5 TO BPST-STATUS
                    END-IF
                ELSE
                    IF BPST-OCTET NOT = 0
                        MOVE 5 TO BPST-STATUS
                    END-IF
                END-IF
            END-PERFORM
            IF BPST-STATUS = 0
                MOVE LOW-VALUES TO BPST-VALUE
                IF BPST-LENGTH > 0
                    MOVE BPST-F-RESULT-TEXT(1:BPST-LENGTH)
                        TO BPST-VALUE(1:BPST-LENGTH)
                END-IF
            END-IF
        END-IF
    END-IF.
BPST-SET-RESULT.
    PERFORM BPST-CHECK
    IF BPST-STATUS = 0
        IF BPST-LENGTH > BPST-F-RESULT-WIDTH
            MOVE 4 TO BPST-STATUS
        ELSE
            PERFORM VARYING BPST-INDEX FROM 1 BY 1
                UNTIL BPST-INDEX > BPST-LENGTH
                    OR BPST-STATUS NOT = 0
                COMPUTE BPST-OCTET =
                    FUNCTION ORD(BPST-VALUE(BPST-INDEX:1)) - 1
                END-COMPUTE
                IF BPST-OCTET < 32 OR BPST-OCTET > 126
                    MOVE 5 TO BPST-STATUS
                END-IF
            END-PERFORM
            IF BPST-STATUS = 0
                MOVE LOW-VALUES TO BPST-F-RESULT-TEXT
                IF BPST-LENGTH > 0
                    MOVE BPST-VALUE(1:BPST-LENGTH)
                        TO BPST-F-RESULT-TEXT(1:BPST-LENGTH)
                END-IF
                MOVE FUNCTION CHAR(FUNCTION MOD(BPST-LENGTH, 256) + 1)
                    TO BPST-F-RESULT-LEN-LO
                MOVE FUNCTION CHAR(
                    FUNCTION INTEGER(BPST-LENGTH / 256) + 1)
                    TO BPST-F-RESULT-LEN-HI
            END-IF
        END-IF
    END-IF.

BPST-FRAME-INIT.
    MOVE BPST-EXPECTED-CONTRACT TO BPST-CONTRACT
    PERFORM BPST-INIT.
BPST-WORK.
    CALL STATIC "l400_service_cobol_borrowed_work_v1"
        USING BY REFERENCE BPST-HOST BPST-WORK-UNITS
        RETURNING BPST-STATUS
    END-CALL.
